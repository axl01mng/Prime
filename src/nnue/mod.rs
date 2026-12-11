//! Évaluation par réseau de neurones (NNUE).
//!
//! # Architecture
//!
//! Le réseau regarde la position de deux points de vue, celui des blancs et
//! celui des noirs. Pour chaque point de vue, l'entrée compte 768 cases
//! binaires, une par pièce possible sur chaque case : 2 propriétaires (soi ou
//! l'adversaire) × 6 types de pièce × 64 cases. Pour les noirs, l'échiquier
//! est retourné verticalement : chaque camp voit la position de son côté.
//!
//! Une même couche de 768 × [`HIDDEN`] poids (la « transformation des
//! entrées ») donne pour chaque point de vue [`HIDDEN`] valeurs : son
//! « accumulateur ». Les deux accumulateurs, celui du camp au trait d'abord,
//! passent par l'activation SCReLU (valeur ramenée entre 0 et 1, puis élevée au
//! carré), et la couche de sortie les réduit à un seul nombre : l'évaluation,
//! du point de vue du camp au trait. Une position et sa symétrique couleurs
//! inversées ont exactement la même évaluation, par construction.
//!
//! # Mises à jour incrémentales
//!
//! Un coup ne change que deux à quatre entrées (pièce déplacée, pièce prise,
//! tour du roque) : l'accumulateur d'une position se déduit de celui de la
//! position précédente en ajoutant et en retirant quelques lignes de poids, au
//! lieu de tout recalculer. C'est le principe du NNUE (*efficiently updatable
//! neural network*). La recherche garde une pile d'accumulateurs, un par
//! demi-coup ([`NnueStack`]), mise à jour paresseusement : seulement quand une
//! position est évaluée.
//!
//! # Calcul en entiers
//!
//! Le réseau est entraîné en nombres flottants ([`train`]), puis ses poids sont
//! arrondis en entiers de 16 bits : ceux de la première couche multipliés par
//! [`QA`], ceux de la couche de sortie par [`QB`]. L'évaluation se fait alors
//! entièrement en entiers, vite et à l'identique sur toutes les machines. Les
//! poids flottants sont bornés à ±[`WEIGHT_LIMIT`] pendant l'entraînement : ainsi,
//! aucun calcul en entiers ne peut déborder.
//!
//! # Calcul vectoriel
//!
//! Les boucles des accumulateurs et de la sortie sont écrites pour que le
//! compilateur les traduise en instructions vectorielles, qui traitent
//! plusieurs neurones à la fois. Sur x86-64, l'exécutable contient deux
//! versions de ces boucles : l'une pour tous les processeurs (128 bits à la
//! fois), l'autre pour ceux qui connaissent AVX2 (256 bits), choisie au
//! moment de l'exécution. Les calculs sont les mêmes, en entiers : les deux
//! versions donnent exactement les mêmes évaluations.
//!
//! Le réseau utilisé par défaut est intégré à l'exécutable
//! (`nets/prime.nnue`).

pub mod data;
pub mod datagen;
pub mod train;

use std::fmt;
use std::sync::OnceLock;

use crate::bitboard::squares;
use crate::board::Board;
use crate::eval::Value;
use crate::moves::Move;
use crate::search::MAX_PLY;
use crate::types::{Color, Piece, PieceType, Square, CASTLING_MOVES};

/// Entrées de chaque point de vue : 2 propriétaires × 6 types × 64 cases.
pub const INPUTS: usize = 768;

/// Neurones de la couche cachée, pour chaque point de vue.
pub const HIDDEN: usize = 256;

/// Échelle des poids et biais de la première couche en entiers.
pub const QA: i32 = 255;

/// Échelle des poids de la couche de sortie en entiers.
pub const QB: i32 = 64;

/// La sortie du réseau, multipliée par `SCALE`, donne l'évaluation en
/// centipions.
pub const SCALE: i32 = 400;

/// Valeur absolue maximale des poids et biais flottants.
pub const WEIGHT_LIMIT: f32 = 1.98;

/// Évaluation maximale, en valeur absolue : très en deçà des scores de mat.
pub const MAX_EVAL: Value = 20_000;

/// Plus grand poids (ou biais) admis en entiers dans la première couche :
/// [`WEIGHT_LIMIT`] × [`QA`]. Un accumulateur, somme du biais et de 32 lignes
/// de poids au plus, reste ainsi loin des limites d'un `i16`.
const MAX_FT: i16 = 505;

/// Plus grand poids admis en entiers dans la couche de sortie :
/// [`WEIGHT_LIMIT`] × [`QB`]. Le produit d'une activation (255 au plus) et
/// d'un poids tient alors dans un `i16`.
const MAX_OUT: i16 = 127;

/// En-tête d'un fichier de réseau : identifiant, version du format, taille de
/// la couche cachée.
const MAGIC: &[u8; 8] = b"PRIMENNU";
const FORMAT_VERSION: u32 = 1;
const HEADER_LEN: usize = 16;

/// Nombre de paramètres du réseau.
const PARAMETERS: usize = INPUTS * HIDDEN + HIDDEN + 2 * HIDDEN + 1;

/// Taille d'un fichier de réseau, en octets.
pub const FILE_LEN: usize = HEADER_LEN + 2 * PARAMETERS;

/// Index de l'entrée « `piece` sur `sq` » vue par le camp `perspective` :
/// d'abord ses propres pièces, puis celles de l'adversaire, chacune par type
/// puis par case ; les cases sont retournées verticalement pour les noirs.
#[inline]
pub fn feature(perspective: Color, piece: Piece, sq: Square) -> usize {
    let owner = if piece.color == perspective { 0 } else { 384 };
    let sq = match perspective {
        Color::White => sq.index(),
        Color::Black => sq.index() ^ 56,
    };
    owner + piece.kind.index() * 64 + sq
}

/// Erreur de lecture d'un fichier de réseau.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkError {
    /// Le fichier ne commence pas par l'identifiant d'un réseau de Prime.
    NotANetwork,
    /// Version du format ou taille de la couche cachée différente de celles
    /// de cet exécutable.
    Incompatible { version: u32, hidden: u32 },
    /// Taille du fichier inattendue.
    WrongLength { expected: usize, actual: usize },
    /// Un poids sort des bornes du calcul en entiers.
    WeightOutOfRange,
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            NetworkError::NotANetwork => write!(f, "not a Prime network file"),
            NetworkError::Incompatible { version, hidden } => write!(
                f,
                "incompatible network (format {version}, {hidden} hidden neurons; \
                 expected format {FORMAT_VERSION}, {HIDDEN} hidden neurons)"
            ),
            NetworkError::WrongLength { expected, actual } => {
                write!(
                    f,
                    "wrong network size ({actual} bytes, expected {expected})"
                )
            }
            NetworkError::WeightOutOfRange => write!(f, "network weight out of range"),
        }
    }
}

impl std::error::Error for NetworkError {}

/// Réseau quantifié, prêt pour l'évaluation en entiers.
#[derive(Clone)]
pub struct Network {
    /// Une ligne de [`HIDDEN`] poids par entrée.
    ft_weights: Box<[[i16; HIDDEN]; INPUTS]>,
    ft_bias: [i16; HIDDEN],
    /// Poids de sortie appliqués à l'accumulateur du camp au trait (0) et à
    /// celui de son adversaire (1).
    out_weights: [[i16; HIDDEN]; 2],
    out_bias: i16,
}

impl Network {
    /// Réseau aux poids nuls : il évalue tout à 0.
    fn zeroed() -> Network {
        let rows = vec![[0; HIDDEN]; INPUTS].into_boxed_slice();
        Network {
            ft_weights: rows.try_into().expect("INPUTS lignes"),
            ft_bias: [0; HIDDEN],
            out_weights: [[0; HIDDEN]; 2],
            out_bias: 0,
        }
    }

    /// Réseau aux poids donnés, dans l'ordre du fichier : poids de la
    /// première couche (entrée par entrée), ses biais, poids de sortie (camp
    /// au trait, puis adversaire) et biais de sortie.
    pub fn from_parameters(
        ft_weights: &[i16],
        ft_bias: &[i16],
        out_weights: &[i16],
        out_bias: i16,
    ) -> Result<Network, NetworkError> {
        let wrong_length = |actual| NetworkError::WrongLength {
            expected: PARAMETERS,
            actual,
        };
        let count = ft_weights.len() + ft_bias.len() + out_weights.len() + 1;
        if ft_weights.len() != INPUTS * HIDDEN
            || ft_bias.len() != HIDDEN
            || out_weights.len() != 2 * HIDDEN
        {
            return Err(wrong_length(count));
        }
        let first_layer = ft_weights.iter().chain(ft_bias);
        if first_layer.into_iter().any(|w| w.abs() > MAX_FT)
            || out_weights.iter().any(|w| w.abs() > MAX_OUT)
        {
            return Err(NetworkError::WeightOutOfRange);
        }
        let mut net = Network::zeroed();
        for (row, weights) in net
            .ft_weights
            .iter_mut()
            .zip(ft_weights.chunks_exact(HIDDEN))
        {
            row.copy_from_slice(weights);
        }
        net.ft_bias.copy_from_slice(ft_bias);
        net.out_weights[0].copy_from_slice(&out_weights[..HIDDEN]);
        net.out_weights[1].copy_from_slice(&out_weights[HIDDEN..]);
        net.out_bias = out_bias;
        Ok(net)
    }

    /// Lit un réseau au format de fichier de Prime.
    pub fn from_bytes(bytes: &[u8]) -> Result<Network, NetworkError> {
        if bytes.len() < HEADER_LEN || &bytes[..8] != MAGIC {
            return Err(NetworkError::NotANetwork);
        }
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 octets"));
        let (version, hidden) = (word(8), word(12));
        if version != FORMAT_VERSION || hidden as usize != HIDDEN {
            return Err(NetworkError::Incompatible { version, hidden });
        }
        if bytes.len() != FILE_LEN {
            return Err(NetworkError::WrongLength {
                expected: FILE_LEN,
                actual: bytes.len(),
            });
        }
        let values: Vec<i16> = bytes[HEADER_LEN..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let (ft_weights, rest) = values.split_at(INPUTS * HIDDEN);
        let (ft_bias, rest) = rest.split_at(HIDDEN);
        let (out_weights, rest) = rest.split_at(2 * HIDDEN);
        Network::from_parameters(ft_weights, ft_bias, out_weights, rest[0])
    }

    /// Le réseau au format de fichier de Prime (entiers petit-boutistes).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(FILE_LEN);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(HIDDEN as u32).to_le_bytes());
        let values = self
            .ft_weights
            .iter()
            .flatten()
            .chain(&self.ft_bias)
            .chain(self.out_weights.iter().flatten())
            .chain([&self.out_bias]);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    /// Calcule entièrement les deux accumulateurs de la position.
    pub fn refresh(&self, board: &Board, acc: &mut Accumulator) {
        for perspective in [Color::White, Color::Black] {
            let values = &mut acc.values[perspective.index()];
            *values = self.ft_bias;
            for sq in squares(board.occupied()) {
                let piece = board.piece_on(sq).expect("case occupée");
                add_row(values, &self.ft_weights[feature(perspective, piece, sq)]);
            }
        }
    }

    /// Accumulateurs de la position qui suit `delta`, déduits de ceux de la
    /// position précédente.
    #[inline]
    fn update(&self, prev: &Accumulator, delta: &Delta, next: &mut Accumulator) {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            // SAFETY : le processeur connaît les instructions AVX2.
            return unsafe { self.update_avx2(prev, delta, next) };
        }
        self.update_portable(prev, delta, next)
    }

    /// [`Network::update`] en instructions AVX2.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn update_avx2(&self, prev: &Accumulator, delta: &Delta, next: &mut Accumulator) {
        self.update_portable(prev, delta, next)
    }

    /// [`Network::update`] pour tous les processeurs.
    #[inline(always)]
    fn update_portable(&self, prev: &Accumulator, delta: &Delta, next: &mut Accumulator) {
        for side in 0..2 {
            let src = &prev.values[side];
            let dst = &mut next.values[side];
            let added = |k: usize| &self.ft_weights[delta.added[k][side] as usize];
            let removed = |k: usize| &self.ft_weights[delta.removed[k][side] as usize];
            match (delta.n_added, delta.n_removed) {
                (0, 0) => *dst = *src,
                (1, 1) => update_1_1(dst, src, added(0), removed(0)),
                (1, 2) => update_1_2(dst, src, added(0), removed(0), removed(1)),
                (2, 2) => update_2_2(dst, src, [added(0), added(1)], [removed(0), removed(1)]),
                other => unreachable!("changement d'entrées impossible : {other:?}"),
            }
        }
    }

    /// Évaluation, du point de vue du camp au trait `stm`, de la position
    /// dont `acc` est l'accumulateur.
    #[inline]
    pub fn output(&self, acc: &Accumulator, stm: Color) -> Value {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            // SAFETY : le processeur connaît les instructions AVX2.
            return unsafe { self.output_avx2(acc, stm) };
        }
        self.output_portable(acc, stm)
    }

    /// [`Network::output`] en instructions AVX2.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn output_avx2(&self, acc: &Accumulator, stm: Color) -> Value {
        self.output_portable(acc, stm)
    }

    /// [`Network::output`] pour tous les processeurs.
    #[inline(always)]
    fn output_portable(&self, acc: &Accumulator, stm: Color) -> Value {
        let us = &acc.values[stm.index()];
        let them = &acc.values[1 - stm.index()];
        // Activations au carré : échelle QA², ramenée à QA × QB après
        // multiplication par les poids et division par QA.
        let sum = i64::from(screlu_dot(us, &self.out_weights[0]))
            + i64::from(screlu_dot(them, &self.out_weights[1]));
        let output = sum / i64::from(QA) + i64::from(self.out_bias);
        let eval = output * i64::from(SCALE) / i64::from(QA * QB);
        eval.clamp(-i64::from(MAX_EVAL), i64::from(MAX_EVAL)) as Value
    }

    /// Évaluation de la position, du point de vue du camp au trait, calculée
    /// entièrement (sans accumulateur précédent).
    pub fn evaluate(&self, board: &Board) -> Value {
        let mut acc = Accumulator::default();
        self.refresh(board, &mut acc);
        self.output(&acc, board.side_to_move())
    }

    /// Réseau de test aux poids en partie tirés au hasard (graine fixe).
    ///
    /// Ses trois premiers neurones comptent le matériel : environ 100
    /// centipions par pion, 300 par cavalier ou fou, 500 par tour, 900 par
    /// dame. Les autres ajoutent un bruit de l'ordre de la centaine de
    /// centipions. Sans matériel, aucune prise ne serait mauvaise : la
    /// quiescence ne couperait presque rien et exploserait dans les positions
    /// tactiques.
    #[cfg(test)]
    pub(crate) fn random(seed: u64) -> Network {
        /// Valeur des pièces en unités d'accumulateur, 6 par pion.
        const VALUES: [i16; 6] = [6, 18, 18, 30, 54, 0];
        const MATERIAL_NEURONS: usize = 3;
        let mut rng = crate::rng::Rng::new(seed);
        let mut draw = |limit: i16| (rng.below(2 * limit as usize + 1) as i16) - limit;
        let mut ft_weights = vec![0; INPUTS * HIDDEN];
        for (input, row) in ft_weights.chunks_exact_mut(HIDDEN).enumerate() {
            // Entrée `input` : pièce du point de vue (0..384) ou adverse.
            let (own, kind) = (input < 384, input % 384 / 64);
            for (j, weight) in row.iter_mut().enumerate() {
                *weight = match (j < MATERIAL_NEURONS, own) {
                    (true, true) => VALUES[kind],
                    (true, false) => -VALUES[kind],
                    (false, _) => draw(10),
                };
            }
        }
        let mut ft_bias = vec![0; HIDDEN];
        let mut out_weights = vec![0; 2 * HIDDEN];
        for j in 0..HIDDEN {
            if j < MATERIAL_NEURONS {
                // Accumulateurs centrés sur 128 : 128 + d pour le camp au
                // trait, 128 − d pour l'adversaire, où d est l'écart de
                // matériel. (128 + d)² − (128 − d)² = 512 d : la sortie est
                // proportionnelle à l'écart.
                ft_bias[j] = 128;
                out_weights[j] = 113;
                out_weights[HIDDEN + j] = -113;
            } else {
                ft_bias[j] = draw(40);
                out_weights[j] = draw(40);
                out_weights[HIDDEN + j] = draw(40);
            }
        }
        Network::from_parameters(&ft_weights, &ft_bias, &out_weights, draw(2000))
            .expect("poids dans les bornes")
    }
}

/// Ajoute une ligne de poids à un accumulateur.
#[inline(always)]
fn add_row(acc: &mut [i16; HIDDEN], row: &[i16; HIDDEN]) {
    for (value, weight) in acc.iter_mut().zip(row) {
        *value = value.wrapping_add(*weight);
    }
}

/// Coup simple : une entrée ajoutée, une retirée.
#[inline(always)]
fn update_1_1(
    dst: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: &[i16; HIDDEN],
    sub: &[i16; HIDDEN],
) {
    for i in 0..HIDDEN {
        dst[i] = src[i].wrapping_add(add[i]).wrapping_sub(sub[i]);
    }
}

/// Prise : une entrée ajoutée, deux retirées.
#[inline(always)]
fn update_1_2(
    dst: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: &[i16; HIDDEN],
    sub1: &[i16; HIDDEN],
    sub2: &[i16; HIDDEN],
) {
    for i in 0..HIDDEN {
        dst[i] = src[i]
            .wrapping_add(add[i])
            .wrapping_sub(sub1[i])
            .wrapping_sub(sub2[i]);
    }
}

/// Roque : deux entrées ajoutées, deux retirées.
#[inline(always)]
fn update_2_2(
    dst: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[i16; HIDDEN]; 2],
    sub: [&[i16; HIDDEN]; 2],
) {
    for i in 0..HIDDEN {
        dst[i] = src[i]
            .wrapping_add(add[0][i])
            .wrapping_add(add[1][i])
            .wrapping_sub(sub[0][i])
            .wrapping_sub(sub[1][i]);
    }
}

/// Somme des activations SCReLU d'un accumulateur, pondérées par `weights` :
/// Σ clamp(x, 0, QA)² × w. Le produit `v × w` tient dans un `i16` (|w| ≤ 127),
/// et le total dans un `i32` (256 termes d'au plus 255 × 32 385).
#[inline(always)]
fn screlu_dot(acc: &[i16; HIDDEN], weights: &[i16; HIDDEN]) -> i32 {
    let mut sum = 0i32;
    for i in 0..HIDDEN {
        let v = acc[i].clamp(0, QA as i16);
        sum = sum.wrapping_add(i32::from(v.wrapping_mul(weights[i])) * i32::from(v));
    }
    sum
}

/// Accumulateurs d'une position : un par point de vue (blancs, noirs).
#[derive(Clone, Copy)]
#[repr(C, align(64))]
pub struct Accumulator {
    values: [[i16; HIDDEN]; 2],
}

impl Default for Accumulator {
    fn default() -> Accumulator {
        Accumulator {
            values: [[0; HIDDEN]; 2],
        }
    }
}

/// Entrées changées par un coup, pour chaque point de vue : au plus deux
/// ajoutées et deux retirées (le roque).
#[derive(Clone, Copy, Debug, Default)]
struct Delta {
    added: [[u16; 2]; 2],
    removed: [[u16; 2]; 2],
    n_added: u8,
    n_removed: u8,
}

impl Delta {
    fn add(&mut self, piece: Piece, sq: Square) {
        self.added[self.n_added as usize] = indices(piece, sq);
        self.n_added += 1;
    }

    fn remove(&mut self, piece: Piece, sq: Square) {
        self.removed[self.n_removed as usize] = indices(piece, sq);
        self.n_removed += 1;
    }

    /// Changements que fera `mv`, lus dans la position avant le coup.
    fn of_move(board: &Board, mv: Move) -> Delta {
        let us = board.side_to_move();
        let (from, to) = (mv.from(), mv.to());
        let piece = board.piece_on(from).expect("pièce à déplacer");
        let mut delta = Delta::default();
        delta.remove(piece, from);
        if mv.is_castle() {
            let side = if mv.kind() == Move::KING_CASTLE { 0 } else { 1 };
            let castling = &CASTLING_MOVES[us.index()][side];
            let rook = Piece::new(us, PieceType::Rook);
            delta.add(piece, to);
            delta.remove(rook, castling.rook_from);
            delta.add(rook, castling.rook_to);
            return delta;
        }
        if mv.is_capture() {
            let victim_square = if mv.is_en_passant() {
                Square::from_coords(to.file(), from.rank())
            } else {
                to
            };
            let victim = board.piece_on(victim_square).expect("pièce prise");
            delta.remove(victim, victim_square);
        }
        let placed = mv.promotion().map_or(piece, |kind| Piece::new(us, kind));
        delta.add(placed, to);
        delta
    }
}

/// Index d'une entrée pour les deux points de vue.
#[inline]
fn indices(piece: Piece, sq: Square) -> [u16; 2] {
    [
        feature(Color::White, piece, sq) as u16,
        feature(Color::Black, piece, sq) as u16,
    ]
}

/// Accumulateur d'un demi-coup de la recherche, et ce qu'a changé le coup
/// qui y mène.
#[derive(Clone, Default)]
struct StackEntry {
    acc: Accumulator,
    delta: Delta,
    /// Faux tant que l'accumulateur n'a pas été calculé.
    computed: bool,
}

/// Pile d'accumulateurs de la recherche, un par demi-coup depuis la racine.
///
/// La recherche y annonce chaque coup avant de le jouer ([`NnueStack::push`])
/// et le retire après l'avoir annulé ([`NnueStack::pop`]). Annoncer un coup ne
/// fait que noter ses changements : l'accumulateur n'est calculé que si la
/// position est évaluée, à partir du plus proche accumulateur déjà calculé.
/// Les positions jamais évaluées (coupées par la table, par exemple) ne
/// coûtent ainsi presque rien.
pub struct NnueStack<'a> {
    net: &'a Network,
    entries: Vec<StackEntry>,
    top: usize,
}

impl<'a> NnueStack<'a> {
    /// Pile vide, pour le réseau `net`.
    pub fn new(net: &'a Network) -> NnueStack<'a> {
        NnueStack {
            net,
            entries: vec![StackEntry::default(); MAX_PLY + 1],
            top: 0,
        }
    }

    /// Repart de la position `board`, racine de la recherche.
    pub fn reset(&mut self, board: &Board) {
        self.top = 0;
        let root = &mut self.entries[0];
        self.net.refresh(board, &mut root.acc);
        root.computed = true;
    }

    /// Annonce le coup `mv`, avant qu'il soit joué sur `board`.
    pub fn push(&mut self, board: &Board, mv: Move) {
        self.top += 1;
        let entry = &mut self.entries[self.top];
        entry.delta = Delta::of_move(board, mv);
        entry.computed = false;
    }

    /// Annonce le coup nul : aucune pièce ne bouge.
    pub fn push_null(&mut self) {
        self.top += 1;
        let entry = &mut self.entries[self.top];
        entry.delta = Delta::default();
        entry.computed = false;
    }

    /// Retire le dernier coup annoncé, une fois annulé.
    pub fn pop(&mut self) {
        self.top -= 1;
    }

    /// Évaluation de `board`, la position courante de la recherche, du point
    /// de vue du camp au trait.
    pub fn evaluate(&mut self, board: &Board) -> Value {
        let mut first = self.top;
        while !self.entries[first].computed {
            first -= 1;
        }
        for ply in first + 1..=self.top {
            let (done, rest) = self.entries.split_at_mut(ply);
            let entry = &mut rest[0];
            self.net
                .update(&done[ply - 1].acc, &entry.delta, &mut entry.acc);
            entry.computed = true;
        }
        self.net
            .output(&self.entries[self.top].acc, board.side_to_move())
    }
}

/// Réseau intégré à l'exécutable.
static EMBEDDED: &[u8] = include_bytes!("../../nets/prime.nnue");

static NETWORK: OnceLock<Network> = OnceLock::new();

/// Le réseau intégré, lu à la première utilisation.
pub fn network() -> &'static Network {
    NETWORK.get_or_init(|| Network::from_bytes(EMBEDDED).expect("réseau intégré valide"))
}

/// Évaluation de la position par le réseau intégré, du point de vue du camp
/// au trait.
pub fn evaluate(board: &Board) -> Value {
    network().evaluate(board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perft::REFERENCE_POSITIONS;
    use crate::rng::Rng;

    /// Position symétrique : échiquier retourné, couleurs inversées.
    fn flipped(board: &Board) -> Board {
        let fen = board.to_fen();
        let fields: Vec<&str> = fen.split_whitespace().collect();
        let swap_case = |c: char| {
            if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c.to_ascii_uppercase()
            }
        };
        let placement: Vec<String> = fields[0]
            .split('/')
            .rev()
            .map(|rank| rank.chars().map(swap_case).collect())
            .collect();
        let side = if fields[1] == "w" { "b" } else { "w" };
        let mut castling: Vec<char> = fields[2].chars().map(swap_case).collect();
        castling.sort_by_key(|c| (c.is_ascii_lowercase(), *c));
        let castling: String = castling.into_iter().collect();
        let ep = match fields[3] {
            "-" => "-".to_string(),
            square => {
                let rank = if &square[1..] == "3" { "6" } else { "3" };
                format!("{}{rank}", &square[..1])
            }
        };
        let fen = format!(
            "{} {side} {castling} {ep} {} {}",
            placement.join("/"),
            fields[4],
            fields[5]
        );
        Board::from_fen(&fen).unwrap_or_else(|err| panic!("{fen} : {err}"))
    }

    #[test]
    fn features_are_mirrored_between_the_two_sides() {
        let white_pawn = Piece::new(Color::White, PieceType::Pawn);
        let black_pawn = Piece::new(Color::Black, PieceType::Pawn);
        assert_eq!(feature(Color::White, white_pawn, Square::E2), 12);
        assert_eq!(feature(Color::Black, white_pawn, Square::E2), 384 + 52);
        assert_eq!(feature(Color::Black, black_pawn, Square::E7), 12);
        assert_eq!(feature(Color::White, black_pawn, Square::E7), 384 + 52);
        let black_king = Piece::new(Color::Black, PieceType::King);
        assert_eq!(feature(Color::White, black_king, Square::H8), INPUTS - 1);
        // Toutes les entrées sont distinctes.
        let mut seen = vec![false; INPUTS];
        for color in [Color::White, Color::Black] {
            for kind in PieceType::ALL {
                for sq in Square::all() {
                    let index = feature(Color::White, Piece::new(color, kind), sq);
                    assert!(!seen[index]);
                    seen[index] = true;
                }
            }
        }
    }

    #[test]
    fn network_files_round_trip_and_are_checked() {
        let net = Network::random(1);
        let bytes = net.to_bytes();
        assert_eq!(bytes.len(), FILE_LEN);
        let again = Network::from_bytes(&bytes).unwrap();
        assert_eq!(again.to_bytes(), bytes);
        let board = Board::startpos();
        assert_eq!(again.evaluate(&board), net.evaluate(&board));

        assert_eq!(
            Network::from_bytes(b"not a network").err(),
            Some(NetworkError::NotANetwork)
        );
        assert_eq!(
            Network::from_bytes(&bytes[..FILE_LEN - 2]).err(),
            Some(NetworkError::WrongLength {
                expected: FILE_LEN,
                actual: FILE_LEN - 2
            })
        );
        let mut other_size = bytes.clone();
        other_size[12] = 128;
        assert!(matches!(
            Network::from_bytes(&other_size),
            Err(NetworkError::Incompatible { .. })
        ));
        // Un poids de sortie trop grand ferait déborder le calcul.
        let mut too_big = bytes.clone();
        let out_weight = FILE_LEN - 4;
        too_big[out_weight..out_weight + 2].copy_from_slice(&200i16.to_le_bytes());
        assert_eq!(
            Network::from_bytes(&too_big).err(),
            Some(NetworkError::WeightOutOfRange)
        );
    }

    /// Parcourt l'arbre des coups jusqu'à `depth` en comparant, à chaque
    /// nœud, l'évaluation incrémentale à un calcul complet ; un coup nul est
    /// essayé là où il est permis.
    fn check_tree(stack: &mut NnueStack, net: &Network, board: &mut Board, depth: u32) {
        assert_eq!(
            stack.evaluate(board),
            net.evaluate(board),
            "évaluation incrémentale fausse : {}",
            board.to_fen()
        );
        if depth == 0 {
            return;
        }
        for mv in board.legal_moves().iter().copied() {
            stack.push(board, mv);
            board.make_move(mv);
            check_tree(stack, net, board, depth - 1);
            board.unmake_move(mv);
            stack.pop();
        }
        if !board.in_check() && board.last_move().map_or(true, |mv| !mv.is_null()) {
            stack.push_null();
            board.make_null_move();
            check_tree(stack, net, board, depth - 1);
            board.unmake_null_move();
            stack.pop();
        }
    }

    #[test]
    fn incremental_updates_match_a_full_computation() {
        // Les positions de référence couvrent roques, prises en passant et
        // promotions (avec ou sans prise).
        let net = Network::random(2);
        let mut stack = NnueStack::new(&net);
        for position in REFERENCE_POSITIONS {
            let mut board = Board::from_fen(position.fen).unwrap();
            stack.reset(&board);
            check_tree(&mut stack, &net, &mut board, 2);
        }
    }

    #[test]
    fn incremental_updates_follow_long_games() {
        // Parties aléatoires : l'accumulateur n'est calculé qu'une fois sur
        // trois, pour que des mises à jour s'enchaînent sans évaluation.
        let net = Network::random(3);
        let mut stack = NnueStack::new(&net);
        let mut rng = Rng::new(4);
        for position in REFERENCE_POSITIONS {
            let mut board = Board::from_fen(position.fen).unwrap();
            stack.reset(&board);
            let mut played = Vec::new();
            while played.len() < MAX_PLY - 1 {
                let moves = board.legal_moves();
                if moves.is_empty() {
                    break;
                }
                let mv = moves[rng.below(moves.len())];
                stack.push(&board, mv);
                board.make_move(mv);
                played.push(mv);
                if played.len() % 3 == 0 {
                    assert_eq!(stack.evaluate(&board), net.evaluate(&board));
                }
            }
            while let Some(mv) = played.pop() {
                board.unmake_move(mv);
                stack.pop();
                assert_eq!(stack.evaluate(&board), net.evaluate(&board));
            }
        }
    }

    #[test]
    fn colour_flipped_positions_get_the_same_evaluation() {
        let net = Network::random(5);
        for position in REFERENCE_POSITIONS {
            let board = Board::from_fen(position.fen).unwrap();
            let mirror = flipped(&board);
            assert_eq!(flipped(&mirror), board);
            assert_eq!(
                net.evaluate(&board),
                net.evaluate(&mirror),
                "{} / {}",
                board.to_fen(),
                mirror.to_fen()
            );
        }
    }

    #[test]
    fn integer_evaluation_follows_the_formula() {
        // Un réseau dont seul le biais de sortie est non nul : l'évaluation
        // vaut biais × SCALE / (QA × QB).
        let zero = vec![0; INPUTS * HIDDEN];
        let net = Network::from_parameters(&zero, &[0; HIDDEN], &[0; 2 * HIDDEN], 16_320).unwrap();
        assert_eq!(net.evaluate(&Board::startpos()), 400);
        // Un seul neurone, qui ne voit que son propre roi en e1 (le roi
        // blanc en e1 pour les blancs, le roi noir en e8 pour les noirs) :
        // activation 100 (sur 255), poids de sortie 64 (soit 1,0) côté camp
        // au trait, nul côté adversaire.
        let mut ft_weights = zero.clone();
        let king = feature(
            Color::White,
            Piece::new(Color::White, PieceType::King),
            Square::E1,
        );
        ft_weights[king * HIDDEN] = 100;
        let mut out_weights = vec![0; 2 * HIDDEN];
        out_weights[0] = 64;
        let net = Network::from_parameters(&ft_weights, &[0; HIDDEN], &out_weights, 0).unwrap();
        let board = Board::from_fen("3k4/8/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        // 100² × 64 / 255 = 2509 (division entière), × 400 / 16 320 = 61.
        assert_eq!(net.evaluate(&board), 61);
        // Noirs au trait : leur roi est en d8, le neurone reste éteint.
        let board = Board::from_fen("3k4/8/8/8/8/8/8/4K3 b - - 0 1").unwrap();
        assert_eq!(net.evaluate(&board), 0);
        // Roi noir en e8 : vu des noirs, c'est « son roi en e1 ».
        let board = Board::from_fen("4k3/8/8/8/8/8/8/4K3 b - - 0 1").unwrap();
        assert_eq!(net.evaluate(&board), 61);
    }

    #[test]
    fn the_embedded_network_loads() {
        let board = Board::startpos();
        assert_eq!(evaluate(&board), network().evaluate(&board));
    }
}
