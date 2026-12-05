//! Entraînement du réseau, en nombres flottants.
//!
//! # Cible
//!
//! Pour chaque position d'entraînement, le réseau apprend à prédire un mélange
//! du score de la recherche et du résultat de la partie, ramenés à une
//! espérance de gain entre 0 et 1 :
//!
//! `cible = (1 − λ) × σ(score / 400) + λ × résultat`
//!
//! où σ est la fonction logistique, λ le poids du résultat
//! ([`TrainSettings::wdl`]), le score et le résultat (1, ½ ou 0) étant pris du
//! point de vue du camp au trait. La prédiction est σ(évaluation / 400), et
//! l'erreur à minimiser est le carré de l'écart entre prédiction et cible. Le
//! diviseur 400 ([`SCALE`]) fait correspondre une avance de 400 centipions à
//! une espérance de gain de 73 %.
//!
//! # Optimisation
//!
//! À chaque époque (un passage sur toutes les positions), les positions sont
//! mélangées puis découpées en lots. Le gradient de l'erreur moyenne d'un lot
//! est calculé en parallèle, chaque fil traitant sa part du lot, puis les
//! poids avancent d'un pas d'Adam. Le taux d'apprentissage décroît en
//! cosinus au fil de l'entraînement, jusqu'au centième de sa valeur initiale.
//! Après chaque pas, les poids sont ramenés entre ±[`WEIGHT_LIMIT`] : le réseau
//! quantifié ([`FloatNetwork::quantize`]) ne peut ainsi pas déborder.
//!
//! Un centième des positions (100 000 au plus) est mis de côté : l'erreur sur
//! ces positions, jamais apprises, montre si le réseau généralise.

use std::f32::consts::PI;
use std::thread;
use std::time::{Duration, Instant};

use super::data::Record;
use super::{
    feature, Network, NetworkError, FORMAT_VERSION, HIDDEN, INPUTS, MAX_FT, MAX_OUT, QA, QB, SCALE,
    WEIGHT_LIMIT,
};
use crate::bitboard::squares;
use crate::board::Board;
use crate::rng::Rng;
use crate::types::{Color, Piece, Square};

/// Coefficients d'Adam : moyennes glissantes du gradient et de son carré, et
/// terme qui évite une division par zéro.
const BETA1: f32 = 0.9;
const BETA2: f32 = 0.999;
const EPSILON: f32 = 1e-8;

/// Taux d'apprentissage final, en fraction du taux initial.
const FINAL_LR_RATIO: f32 = 0.01;

/// Une position sur `VALIDATION_DIVISOR` est mise de côté pour la validation,
/// [`MAX_VALIDATION`] au plus.
const VALIDATION_DIVISOR: usize = 100;
const MAX_VALIDATION: usize = 100_000;

/// Réglages de l'entraînement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrainSettings {
    /// Neurones de la couche cachée. Seul [`HIDDEN`] permet de quantifier le
    /// réseau ; d'autres tailles servent aux essais et aux tests.
    pub hidden: usize,
    /// Nombre de passages sur les positions.
    pub epochs: u32,
    /// Positions par lot.
    pub batch_size: usize,
    /// Taux d'apprentissage initial.
    pub lr: f32,
    /// Poids du résultat de la partie dans la cible (λ), entre 0 et 1.
    pub wdl: f32,
    /// Fils de calcul.
    pub threads: usize,
    /// Graine de l'initialisation des poids et du mélange des positions.
    pub seed: u64,
}

impl Default for TrainSettings {
    fn default() -> TrainSettings {
        TrainSettings {
            hidden: HIDDEN,
            epochs: 30,
            batch_size: 16_384,
            lr: 0.001,
            wdl: 0.3,
            threads: 1,
            seed: 0,
        }
    }
}

/// Bilan d'une époque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EpochReport {
    /// Numéro de l'époque, à partir de 1.
    pub epoch: u32,
    /// Erreur moyenne sur les positions apprises pendant l'époque.
    pub train_loss: f32,
    /// Erreur moyenne sur les positions de validation, à la fin de l'époque
    /// (`None` s'il n'y en a pas).
    pub validation_loss: Option<f32>,
    /// Taux d'apprentissage du dernier pas.
    pub lr: f32,
    /// Durée de l'entraînement depuis son début.
    pub elapsed: Duration,
}

/// Réseau en nombres flottants, à la couche cachée de taille quelconque.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatNetwork {
    hidden: usize,
    /// Tous les paramètres, dans l'ordre du fichier de réseau : poids de la
    /// première couche (entrée par entrée), ses biais, poids de sortie (camp
    /// au trait, puis adversaire) et biais de sortie.
    params: Vec<f32>,
}

/// Entrées actives d'une position, vues par le camp au trait (`us`) et par
/// son adversaire (`them`).
struct Features {
    us: [u16; 64],
    them: [u16; 64],
    len: usize,
}

impl Features {
    fn new(stm: Color, pieces: impl Iterator<Item = (Piece, Square)>) -> Features {
        let mut features = Features {
            us: [0; 64],
            them: [0; 64],
            len: 0,
        };
        for (piece, sq) in pieces {
            features.us[features.len] = feature(stm, piece, sq) as u16;
            features.them[features.len] = feature(!stm, piece, sq) as u16;
            features.len += 1;
        }
        features
    }

    fn of_record(record: &Record) -> Features {
        Features::new(record.side_to_move(), record.pieces())
    }

    fn us(&self) -> &[u16] {
        &self.us[..self.len]
    }

    fn them(&self) -> &[u16] {
        &self.them[..self.len]
    }
}

/// Accumulateurs d'une position, puis leurs gradients.
struct Scratch {
    us: Vec<f32>,
    them: Vec<f32>,
}

impl Scratch {
    fn new(hidden: usize) -> Scratch {
        Scratch {
            us: vec![0.0; hidden],
            them: vec![0.0; hidden],
        }
    }
}

impl FloatNetwork {
    /// Réseau initialisé au hasard : les poids de chaque couche sont tirés
    /// uniformément entre ±1/√n, où n est le nombre d'entrées de la couche ;
    /// les biais sont nuls.
    pub fn random(hidden: usize, rng: &mut Rng) -> FloatNetwork {
        let mut net = FloatNetwork {
            hidden,
            params: vec![0.0; (INPUTS + 3) * hidden + 1],
        };
        let ft_limit = 1.0 / (INPUTS as f32).sqrt();
        let out_limit = 1.0 / ((2 * hidden) as f32).sqrt();
        let (ft_end, out, out_end) = (net.ft_bias_start(), net.out_start(), net.out_bias());
        for w in &mut net.params[..ft_end] {
            *w = uniform(rng, ft_limit);
        }
        for w in &mut net.params[out..out_end] {
            *w = uniform(rng, out_limit);
        }
        net
    }

    /// Neurones de la couche cachée.
    pub fn hidden(&self) -> usize {
        self.hidden
    }

    /// Début des biais de la première couche dans les paramètres.
    fn ft_bias_start(&self) -> usize {
        INPUTS * self.hidden
    }

    /// Début des poids de sortie.
    fn out_start(&self) -> usize {
        (INPUTS + 1) * self.hidden
    }

    /// Place du biais de sortie (le dernier paramètre).
    fn out_bias(&self) -> usize {
        (INPUTS + 3) * self.hidden
    }

    /// Évaluation de `board`, en centipions, du point de vue du camp au trait.
    pub fn evaluate(&self, board: &Board) -> f32 {
        let pieces =
            squares(board.occupied()).map(|sq| (board.piece_on(sq).expect("case occupée"), sq));
        let features = Features::new(board.side_to_move(), pieces);
        self.forward(&features, &mut Scratch::new(self.hidden)) * SCALE as f32
    }

    /// Accumulateur d'un point de vue : biais plus lignes des entrées actives.
    fn accumulate(&self, features: &[u16], acc: &mut [f32]) {
        let h = self.hidden;
        let bias = self.ft_bias_start();
        acc.copy_from_slice(&self.params[bias..bias + h]);
        for &f in features {
            add_into(acc, &self.params[f as usize * h..][..h]);
        }
    }

    /// Sortie du réseau (l'évaluation divisée par [`SCALE`]). Les
    /// accumulateurs restent dans `scratch`.
    fn forward(&self, features: &Features, scratch: &mut Scratch) -> f32 {
        self.accumulate(features.us(), &mut scratch.us);
        self.accumulate(features.them(), &mut scratch.them);
        let (w_us, w_them) = self.params[self.out_start()..self.out_bias()].split_at(self.hidden);
        let mut sum = self.params[self.out_bias()];
        for i in 0..self.hidden {
            sum += screlu(scratch.us[i]) * w_us[i] + screlu(scratch.them[i]) * w_them[i];
        }
        sum
    }

    /// Ajoute à `grad` le gradient de l'erreur sur une position, et renvoie
    /// cette erreur.
    fn backprop(
        &self,
        features: &Features,
        target: f32,
        scratch: &mut Scratch,
        grad: &mut [f32],
    ) -> f32 {
        let prediction = sigmoid(self.forward(features, scratch));
        let error = prediction - target;
        // Dérivée de l'erreur par rapport à la sortie du réseau.
        let g = 2.0 * error * prediction * (1.0 - prediction);

        let h = self.hidden;
        let (out, out_bias) = (self.out_start(), self.out_bias());
        let (w_us, w_them) = self.params[out..out_bias].split_at(h);
        grad[out_bias] += g;
        let (g_us, g_them) = grad[out..out_bias].split_at_mut(h);
        for i in 0..h {
            let (x_us, x_them) = (scratch.us[i], scratch.them[i]);
            g_us[i] += g * screlu(x_us);
            g_them[i] += g * screlu(x_them);
            // Chaque accumulateur cède la place à son gradient.
            scratch.us[i] = g * w_us[i] * screlu_slope(x_us);
            scratch.them[i] = g * w_them[i] * screlu_slope(x_them);
        }

        let bias = self.ft_bias_start();
        for i in 0..h {
            grad[bias + i] += scratch.us[i] + scratch.them[i];
        }
        // Une même entrée peut être active pour les deux points de vue : ses
        // poids reçoivent alors les deux contributions.
        for &f in features.us() {
            add_into(&mut grad[f as usize * h..][..h], &scratch.us);
        }
        for &f in features.them() {
            add_into(&mut grad[f as usize * h..][..h], &scratch.them);
        }
        error * error
    }

    /// Erreur sur une position, sans gradient.
    fn error(&self, record: &Record, wdl: f32, scratch: &mut Scratch) -> f32 {
        let prediction = sigmoid(self.forward(&Features::of_record(record), scratch));
        (prediction - target(record, wdl)).powi(2)
    }

    /// Erreur moyenne sur `records`, calculée par `threads` fils.
    pub fn loss(&self, records: &[Record], wdl: f32, threads: usize) -> f32 {
        if records.is_empty() {
            return 0.0;
        }
        let total: f64 = in_parallel(records, threads, |part| {
            let mut scratch = Scratch::new(self.hidden);
            part.iter()
                .map(|record| f64::from(self.error(record, wdl, &mut scratch)))
                .sum::<f64>()
        })
        .into_iter()
        .sum();
        (total / records.len() as f64) as f32
    }

    /// Gradient de l'erreur sur `batch`. Chaque fil traite une part du lot et
    /// écrit son gradient dans son tampon de `grads` : le gradient du lot est
    /// la somme des tampons utilisés, dont le nombre est renvoyé avec la somme
    /// des erreurs.
    fn batch_gradient(&self, batch: &[Record], wdl: f32, grads: &mut [Vec<f32>]) -> (f64, usize) {
        let chunk = ceil_div(batch.len(), grads.len()).max(1);
        let parts: Vec<(&[Record], &mut Vec<f32>)> =
            batch.chunks(chunk).zip(grads.iter_mut()).collect();
        let used = parts.len();
        let work = |(part, grad): (&[Record], &mut Vec<f32>)| {
            grad.fill(0.0);
            let mut scratch = Scratch::new(self.hidden);
            part.iter()
                .map(|record| {
                    let features = Features::of_record(record);
                    f64::from(self.backprop(&features, target(record, wdl), &mut scratch, grad))
                })
                .sum::<f64>()
        };
        let loss = if used == 1 {
            parts.into_iter().map(work).sum()
        } else {
            thread::scope(|scope| {
                let work = &work;
                let handles: Vec<_> = parts
                    .into_iter()
                    .map(|part| scope.spawn(move || work(part)))
                    .collect();
                handles
                    .into_iter()
                    .map(|handle| handle.join().expect("fil d'entraînement"))
                    .sum()
            })
        };
        (loss, used)
    }

    /// Réseau quantifié, pour l'évaluation en entiers. La couche cachée doit
    /// compter [`HIDDEN`] neurones.
    pub fn quantize(&self) -> Result<Network, NetworkError> {
        if self.hidden != HIDDEN {
            return Err(NetworkError::Incompatible {
                version: FORMAT_VERSION,
                hidden: self.hidden as u32,
            });
        }
        let round = |x: f32, scale: i32, limit: i16| {
            let limit = i32::from(limit);
            ((x * scale as f32).round() as i32).clamp(-limit, limit) as i16
        };
        let (bias, out, out_bias) = (self.ft_bias_start(), self.out_start(), self.out_bias());
        let quantize = |range: std::ops::Range<usize>, scale, limit| -> Vec<i16> {
            self.params[range]
                .iter()
                .map(|&x| round(x, scale, limit))
                .collect()
        };
        Network::from_parameters(
            &quantize(0..bias, QA, MAX_FT),
            &quantize(bias..out, QA, MAX_FT),
            &quantize(out..out_bias, QB, MAX_OUT),
            round(self.params[out_bias], QA * QB, i16::MAX),
        )
    }
}

/// Moyennes glissantes d'Adam, pour chaque paramètre.
struct Adam {
    m: Vec<f32>,
    v: Vec<f32>,
    steps: i32,
}

impl Adam {
    fn new(len: usize) -> Adam {
        Adam {
            m: vec![0.0; len],
            v: vec![0.0; len],
            steps: 0,
        }
    }

    /// Un pas d'Adam de taux `lr`, d'après le gradient total `grads` (somme
    /// des tampons) d'un lot de `batch_len` positions. Les poids sont ensuite
    /// ramenés entre ±[`WEIGHT_LIMIT`]. Le travail est réparti entre
    /// `threads` fils, chacun sur une tranche des paramètres.
    fn step(
        &mut self,
        params: &mut [f32],
        grads: &[Vec<f32>],
        batch_len: usize,
        lr: f32,
        threads: usize,
    ) {
        self.steps += 1;
        let step_size = lr * (1.0 - BETA2.powi(self.steps)).sqrt() / (1.0 - BETA1.powi(self.steps));
        let scale = 1.0 / batch_len as f32;
        let update = |offset: usize, p: &mut [f32], m: &mut [f32], v: &mut [f32]| {
            for i in 0..p.len() {
                let g = grads.iter().map(|grad| grad[offset + i]).sum::<f32>() * scale;
                m[i] = BETA1 * m[i] + (1.0 - BETA1) * g;
                v[i] = BETA2 * v[i] + (1.0 - BETA2) * g * g;
                p[i] = (p[i] - step_size * m[i] / (v[i].sqrt() + EPSILON))
                    .clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
            }
        };
        if threads <= 1 {
            update(0, params, &mut self.m, &mut self.v);
            return;
        }
        let chunk = ceil_div(params.len(), threads);
        thread::scope(|scope| {
            let slices = params
                .chunks_mut(chunk)
                .zip(self.m.chunks_mut(chunk))
                .zip(self.v.chunks_mut(chunk));
            for (index, ((p, m), v)) in slices.enumerate() {
                let update = &update;
                scope.spawn(move || update(index * chunk, p, m, v));
            }
        });
    }
}

/// Entraîne un réseau sur `records`. À la fin de chaque époque, `on_epoch`
/// reçoit le réseau et le bilan de l'époque.
pub fn train(
    mut records: Vec<Record>,
    settings: &TrainSettings,
    mut on_epoch: impl FnMut(&FloatNetwork, &EpochReport),
) -> FloatNetwork {
    let start = Instant::now();
    let threads = settings.threads.max(1);
    let batch_size = settings.batch_size.max(1);
    let mut rng = Rng::new(settings.seed);
    let mut net = FloatNetwork::random(settings.hidden, &mut rng);

    rng.shuffle(&mut records);
    let validation_len = (records.len() / VALIDATION_DIVISOR).min(MAX_VALIDATION);
    let (validation, training) = records.split_at_mut(validation_len);

    let total_steps = ceil_div(training.len(), batch_size) * settings.epochs as usize;
    let mut adam = Adam::new(net.params.len());
    let mut grads = vec![vec![0.0; net.params.len()]; threads];
    let mut step = 0;
    for epoch in 1..=settings.epochs {
        rng.shuffle(training);
        let mut loss = 0.0;
        let mut lr = settings.lr;
        for batch in training.chunks(batch_size) {
            lr = cosine_lr(settings.lr, step, total_steps);
            let (batch_loss, used) = net.batch_gradient(batch, settings.wdl, &mut grads);
            adam.step(&mut net.params, &grads[..used], batch.len(), lr, threads);
            loss += batch_loss;
            step += 1;
        }
        let report = EpochReport {
            epoch,
            train_loss: (loss / training.len().max(1) as f64) as f32,
            validation_loss: (!validation.is_empty())
                .then(|| net.loss(validation, settings.wdl, threads)),
            lr,
            elapsed: start.elapsed(),
        };
        on_epoch(&net, &report);
    }
    net
}

/// Applique `work` à des parts à peu près égales de `items`, chacune dans
/// son fil, et renvoie les résultats dans l'ordre des parts.
fn in_parallel<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    work: impl Fn(&[T]) -> R + Sync,
) -> Vec<R> {
    let chunk = ceil_div(items.len(), threads.max(1)).max(1);
    if items.len() <= chunk {
        return vec![work(items)];
    }
    thread::scope(|scope| {
        let work = &work;
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || work(part)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("fil de calcul"))
            .collect()
    })
}

/// Cible d'une position, du point de vue du camp au trait (voir la
/// documentation du module).
fn target(record: &Record, wdl: f32) -> f32 {
    let stm = record.side_to_move();
    let score = match stm {
        Color::White => f32::from(record.score()),
        Color::Black => -f32::from(record.score()),
    };
    (1.0 - wdl) * sigmoid(score / SCALE as f32) + wdl * record.outcome().points_for(stm)
}

/// Taux d'apprentissage au pas `step` d'un entraînement de `total` pas :
/// décroissance en cosinus, de `lr` à `lr × FINAL_LR_RATIO`.
fn cosine_lr(lr: f32, step: usize, total: usize) -> f32 {
    let progress = if total > 1 {
        step as f32 / (total - 1) as f32
    } else {
        0.0
    };
    let min = lr * FINAL_LR_RATIO;
    min + 0.5 * (lr - min) * (1.0 + (PI * progress).cos())
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Activation SCReLU : valeur ramenée entre 0 et 1, puis élevée au carré.
fn screlu(x: f32) -> f32 {
    let clipped = x.clamp(0.0, 1.0);
    clipped * clipped
}

/// Dérivée de SCReLU.
fn screlu_slope(x: f32) -> f32 {
    if x > 0.0 && x < 1.0 {
        2.0 * x
    } else {
        0.0
    }
}

/// Réel tiré uniformément entre ±`limit`.
fn uniform(rng: &mut Rng, limit: f32) -> f32 {
    (2.0 * rng.unit() - 1.0) * limit
}

/// `dst += src`, terme à terme.
#[inline(always)]
fn add_into(dst: &mut [f32], src: &[f32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d += s;
    }
}

/// Quotient arrondi au-dessus (`divisor` > 0).
fn ceil_div(value: usize, divisor: usize) -> usize {
    (value + divisor - 1) / divisor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nnue::data::Outcome;
    use crate::perft::REFERENCE_POSITIONS;
    use crate::types::PieceType;

    #[test]
    fn targets_mix_the_score_and_the_result() {
        let board = Board::startpos();
        let record = Record::new(&board, 400, Outcome::WhiteWins);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(close(target(&record, 0.0), sigmoid(1.0)));
        assert!(close(target(&record, 1.0), 1.0));
        assert!(close(target(&record, 0.5), 0.5 * sigmoid(1.0) + 0.5));
        // Les noirs au trait : score et résultat changent de signe.
        let black =
            Board::from_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1").unwrap();
        let record = Record::new(&black, 400, Outcome::WhiteWins);
        assert!(close(target(&record, 0.0), sigmoid(-1.0)));
        assert!(close(target(&record, 1.0), 0.0));
    }

    #[test]
    fn the_learning_rate_decays_along_a_cosine() {
        assert_eq!(cosine_lr(0.01, 0, 100), 0.01);
        assert!((cosine_lr(0.01, 99, 100) - 0.0001).abs() < 1e-7);
        assert!((cosine_lr(0.01, 33, 67) - 0.00505).abs() < 1e-6);
        let rates: Vec<f32> = (0..100).map(|step| cosine_lr(0.01, step, 100)).collect();
        assert!(rates.windows(2).all(|pair| pair[1] < pair[0]));
        assert_eq!(cosine_lr(0.01, 0, 1), 0.01);
    }

    #[test]
    fn gradients_match_finite_differences() {
        let hidden = 8;
        let mut rng = Rng::new(1);
        let mut net = FloatNetwork::random(hidden, &mut rng);
        // Biais de la première couche entre 0,1 et 0,6 : les accumulateurs
        // tombent presque tous dans la partie active de SCReLU (entre 0 et
        // 1). Poids et biais de sortie plus grands qu'à l'initialisation, pour
        // que chaque couche pèse sur l'erreur.
        let (bias, out) = (net.ft_bias_start(), net.out_start());
        for b in &mut net.params[bias..out] {
            *b = 0.35 + uniform(&mut rng, 0.25);
        }
        for x in &mut net.params[out..] {
            *x = uniform(&mut rng, 0.3);
        }
        let board = Board::from_fen(REFERENCE_POSITIONS[1].fen).unwrap();
        let record = Record::new(&board, 150, Outcome::WhiteWins);
        let features = Features::of_record(&record);
        let target = target(&record, 0.4);
        let mut grad = vec![0.0; net.params.len()];
        net.backprop(&features, target, &mut Scratch::new(hidden), &mut grad);

        let loss = |net: &FloatNetwork| {
            let prediction = sigmoid(net.forward(&features, &mut Scratch::new(hidden)));
            (prediction - target).powi(2)
        };
        // Poids de quelques entrées actives des deux points de vue, tous les
        // biais et poids de sortie, et une entrée inactive.
        let inactive = (0..INPUTS as u16)
            .find(|f| !features.us().contains(f) && !features.them().contains(f))
            .unwrap();
        let mut checked: Vec<usize> = Vec::new();
        for f in [
            features.us[0],
            features.us[5],
            features.them[0],
            features.them[7],
            inactive,
        ] {
            checked.extend(f as usize * hidden..(f as usize + 1) * hidden);
        }
        checked.extend(bias..net.params.len());
        let mut nonzero = 0;
        for index in checked {
            let eps = 1e-3;
            let mut plus = net.clone();
            plus.params[index] += eps;
            let mut minus = net.clone();
            minus.params[index] -= eps;
            let numeric = (loss(&plus) - loss(&minus)) / (2.0 * eps);
            assert!(
                (numeric - grad[index]).abs() <= 1e-5 + 0.02 * numeric.abs(),
                "paramètre {index} : {} au lieu de {numeric}",
                grad[index]
            );
            if grad[index].abs() > 1e-4 {
                nonzero += 1;
            }
        }
        assert_eq!(grad[inactive as usize * hidden], 0.0);
        // 4 × 8 poids d'entrées actives, 8 biais, 16 poids de sortie et le
        // biais de sortie : presque tous ont un gradient.
        assert!(nonzero >= 50, "{nonzero}");
    }

    /// Positions de parties jouées au hasard, notées par leur seul matériel.
    fn material_records(count: usize, rng: &mut Rng) -> Vec<Record> {
        const VALUES: [i32; 6] = [100, 300, 300, 500, 900, 0];
        let mut records = Vec::new();
        while records.len() < count {
            let mut board = Board::startpos();
            for ply in 0..120 {
                let moves = board.legal_moves();
                if moves.is_empty() {
                    break;
                }
                board.make_move(moves[rng.below(moves.len())]);
                if ply % 5 == 4 {
                    let material: i32 = squares(board.occupied())
                        .map(|sq| {
                            let piece = board.piece_on(sq).unwrap();
                            let value = VALUES[piece.kind.index()];
                            if piece.color == Color::White {
                                value
                            } else {
                                -value
                            }
                        })
                        .sum();
                    let outcome = match material.signum() {
                        1 => Outcome::WhiteWins,
                        -1 => Outcome::BlackWins,
                        _ => Outcome::Draw,
                    };
                    records.push(Record::new(&board, material as i16, outcome));
                }
            }
        }
        records.truncate(count);
        records
    }

    #[test]
    fn the_network_learns_material() {
        let records = material_records(12_000, &mut Rng::new(2));
        let settings = TrainSettings {
            hidden: 32,
            epochs: 12,
            batch_size: 256,
            lr: 0.01,
            wdl: 0.0,
            threads: 2,
            seed: 3,
        };
        // Erreur du réseau avant l'entraînement (même graine, même
        // initialisation).
        let untrained = FloatNetwork::random(32, &mut Rng::new(3)).loss(&records, 0.0, 2);
        let mut reports = Vec::new();
        let net = train(records, &settings, |_, report| reports.push(*report));
        assert_eq!(reports.len(), 12);
        let last = reports[11].validation_loss.unwrap();
        assert!(last * 3.0 < untrained, "{untrained} puis {last}");
        assert!(reports[11].train_loss < reports[0].train_loss);

        // Une dame de plus ou de moins se voit, quel que soit le camp au
        // trait.
        let eval = |fen: &str| net.evaluate(&Board::from_fen(fen).unwrap());
        let no_black_queen = "rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
        let no_white_queen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNB1KBNR";
        assert!(eval(&format!("{no_black_queen} w KQkq - 0 1")) > 300.0);
        assert!(eval(&format!("{no_black_queen} b KQkq - 0 1")) < -300.0);
        assert!(eval(&format!("{no_white_queen} w KQkq - 0 1")) < -300.0);
        assert!(eval(&format!("{no_white_queen} b KQkq - 0 1")) > 300.0);
    }

    #[test]
    fn the_quantized_network_follows_the_float_one() {
        let mut rng = Rng::new(4);
        let mut net = FloatNetwork::random(HIDDEN, &mut rng);
        // Poids plus grands qu'à l'initialisation : des évaluations de
        // quelques centaines de centipions.
        let (bias, out) = (net.ft_bias_start(), net.out_start());
        for w in &mut net.params[..bias] {
            *w = uniform(&mut rng, 0.05);
        }
        for b in &mut net.params[bias..out] {
            *b = uniform(&mut rng, 0.2);
        }
        for w in &mut net.params[out..] {
            *w = uniform(&mut rng, 0.5);
        }
        let quantized = net.quantize().unwrap();
        // L'écart vient surtout de l'arrondi des poids de la première couche
        // au 1/255 : quelques centipions.
        let mut largest = 0.0f32;
        for position in REFERENCE_POSITIONS {
            let board = Board::from_fen(position.fen).unwrap();
            let float = net.evaluate(&board);
            let int = quantized.evaluate(&board) as f32;
            assert!(
                (float - int).abs() <= 15.0,
                "{} : {float} contre {int}",
                position.name
            );
            largest = largest.max(float.abs());
        }
        assert!(largest > 50.0, "{largest}");

        // Les poids hors bornes sont ramenés aux bornes du calcul en entiers.
        let mut big = net.clone();
        big.params.iter_mut().for_each(|x| *x = 5.0);
        assert!(big.quantize().is_ok());
        // Seule la taille de couche cachée du moteur se quantifie.
        assert_eq!(
            FloatNetwork::random(8, &mut rng).quantize().err(),
            Some(NetworkError::Incompatible {
                version: FORMAT_VERSION,
                hidden: 8
            })
        );
    }

    #[test]
    fn features_see_the_board_from_the_side_to_move() {
        let board = Board::from_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 1").unwrap();
        let record = Record::new(&board, 0, Outcome::Draw);
        let features = Features::of_record(&record);
        let pawn = Piece::new(Color::White, PieceType::Pawn);
        // Les noirs au trait : le pion blanc est une pièce adverse pour
        // eux, une pièce propre pour les blancs.
        assert!(features
            .us()
            .contains(&(feature(Color::Black, pawn, Square::E2) as u16)));
        assert!(features
            .them()
            .contains(&(feature(Color::White, pawn, Square::E2) as u16)));
        assert_eq!(features.len, 3);
    }
}
