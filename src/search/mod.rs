//! Recherche : négamax avec élagage alpha-bêta.
//!
//! # Organisation
//!
//! - **Approfondissement itératif** : la recherche cherche à la profondeur 1,
//!   puis 2, 3… Chaque itération profite des précédentes : le meilleur coup de
//!   l'itération précédente est essayé en premier à la racine, et la table de
//!   transposition fournit le meilleur coup connu de chaque position déjà vue.
//!   Ainsi ordonnée, la recherche à la profondeur n coûte moins cher qu'une
//!   recherche directe, et elle peut s'arrêter à tout moment.
//! - **Fenêtre d'aspiration** : à partir de la profondeur 4, la racine est
//!   cherchée dans une fenêtre étroite autour du score de l'itération
//!   précédente, élargie et cherchée de nouveau si le score en sort.
//! - **Tri des coups** ([`ordering`]) : coup de la table, puis prises qui ne
//!   perdent pas de matériel (MVV-LVA et [`see`]), coups killers, coups
//!   tranquilles selon l'historique (simple et des suites de coups), et enfin
//!   prises perdantes.
//! - **Table de transposition** ([`tt`]) : coupe les positions déjà cherchées
//!   assez profondément.
//! - **Recherche à fenêtre nulle** (PVS) : le premier coup de chaque nœud est
//!   cherché avec la fenêtre `[alpha, beta]`, les suivants avec la fenêtre
//!   nulle `[alpha, alpha + 1]`, qui répond seulement « mieux qu'alpha ou
//!   non » à moindre coût. Un coup qui fait mieux est cherché de nouveau,
//!   avec la fenêtre complète. Le résultat reste exact.
//! - **Extension des échecs** : un coup qui donne échec est cherché un
//!   demi-coup plus loin, la réponse étant forcée.
//! - **Réduction des coups tardifs** (LMR) : grâce au tri, un coup tranquille
//!   essayé tard a peu de chances d'être le meilleur. Il est d'abord cherché
//!   moins profondément, d'autant moins que l'historique le juge mauvais ;
//!   s'il surprend en faisant mieux qu'alpha, il est cherché de nouveau à
//!   pleine profondeur.
//! - **Réduction des nœuds inconnus** : un nœud dont la table ne connaît
//!   aucun coup est cherché un demi-coup moins profond.
//! - **Élagage par coup nul** : si le camp au trait, même en passant son tour,
//!   garde un score d'au moins bêta (recherche réduite), la position est
//!   coupée sans examiner ses coups.
//! - **Élagages près de l'horizon**, d'après l'évaluation statique : une
//!   position dont l'évaluation dépasse largement bêta est coupée (« reverse
//!   futility pruning ») ; ne sont pas cherchés les coups tranquilles qui ne
//!   peuvent pas ramener le score à alpha (« futility pruning »), les coups
//!   tranquilles les plus tardifs (« late move pruning ») et les coups qui
//!   perdent trop de matériel ([`see`]). Jamais sur la variante principale,
//!   ni en échec, ni pour un coup qui donne échec.
//! - **Recherche de quiescence** : à l'horizon, au lieu d'évaluer une position
//!   en plein échange, la recherche continue avec les seules prises (et
//!   promotions en dame) jusqu'à une position calme. Le camp au trait peut
//!   toujours refuser de prendre (« stand pat ») : l'évaluation statique est
//!   une borne inférieure de son score. Les prises qui perdent du matériel,
//!   ou qui ne peuvent pas ramener le score à alpha, sont écartées.
//!
//! Ces réductions et ces élagages sont des paris : ils peuvent manquer un coup
//! que la recherche complète aurait vu, en échange d'un arbre bien plus petit,
//! donc d'une recherche plus profonde dans le même temps.
//!
//! [`Searcher::search`] cherche jusqu'à une profondeur donnée (ligne de
//! commande, tests, banc d'essai) ; [`Searcher::think`] cherche sous des
//! limites de profondeur, de nœuds ou de temps, et s'arrête sur ordre (UCI).
//!
//! # Recherche parallèle
//!
//! Avec plusieurs fils d'exécution ([`Searcher::set_threads`]), la recherche
//! suit le schéma « Lazy SMP » : chaque fil cherche la même position par
//! approfondissement itératif, avec ses propres coups killers, ses propres
//! historiques et sa propre variante principale, et tous partagent la table de
//! transposition. Le travail n'est pas réparti explicitement : un fil qui a
//! fini de chercher une position y laisse son résultat, qu'un autre fil trouve
//! dans la table au lieu de chercher la position à son tour. Les fils
//! s'écartent vite les uns des autres (killers et historique différents,
//! résultats arrivés dans la table à des moments différents) : ils explorent
//! des coups différents en même temps, et chacun profite du travail des
//! autres.
//!
//! Le fil principal décide seul : il surveille le temps, publie les lignes
//! `info`, donne le coup, et arrête les fils auxiliaires quand il s'arrête.
//! Avec un seul fil, la recherche est exactement celle d'avant la v0.8.
//!
//! # Plusieurs variantes
//!
//! Pour connaître non seulement le meilleur coup mais les suivants
//! ([`Limits::multipv`], option UCI `MultiPV`), chaque profondeur cherche la
//! racine plusieurs fois : la deuxième fois sans le premier coup de la
//! meilleure variante, la troisième sans ceux des deux premières, et ainsi
//! de suite. Chaque variante garde sa fenêtre d'aspiration d'une profondeur
//! à l'autre. Un mat trouvé n'arrête la recherche que si toutes les variantes
//! en sont. Avec une seule variante (par défaut), la recherche n'en est pas
//! changée : elle visite exactement les mêmes nœuds.
//!
//! # Évaluation
//!
//! Les feuilles sont évaluées par le réseau de neurones intégré
//! ([`crate::nnue`]), ou par l'évaluation classique terme par terme
//! ([`crate::eval`]) si on la choisit ([`Searcher::set_evaluator`]). Avec le
//! réseau, chaque fil garde une pile d'accumulateurs, mise à jour à chaque
//! coup qu'il joue. La sortie du réseau garde les connaissances de finale de
//! l'évaluation classique ([`eval::with_endgame_knowledge`]) : le réseau seul
//! ne sait pas que roi et cavalier ne peuvent pas mater, ni mater avec fou et
//! cavalier.
//!
//! # Scores
//!
//! Un score est toujours exprimé du point de vue du camp au trait, en
//! centipions. Un mat se note relativement à la racine : `MATE - n` quand le
//! camp au trait mate en `n` demi-coups, `-MATE + n` quand il est maté en `n`
//! demi-coups. Le moteur préfère ainsi le mat le plus rapide, et retarde le
//! plus possible un mat qu'il subit.
//!
//! Juste au-dessous des mats viennent les gains selon les tables de finales :
//! `TB_WIN - n` pour une position gagnée atteinte à `n` demi-coups de la
//! racine. Comme un mat, un tel score est sûr ([`is_decisive`]) : les
//! élagages qui parient sur l'évaluation ne s'y appliquent pas.
//!
//! # Tables de finales
//!
//! Avec des tables Syzygy ([`Searcher::set_tablebases`], voir
//! [`crate::syzygy`]), une racine qui y figure n'est cherchée que parmi ses
//! meilleurs coups selon les tables, et son score est leur verdict. Avec les
//! tables de distance (DTZ), ces coups gardent le gain dans les limites de la
//! règle des 50 coups : la recherche choisit parmi eux sans consulter les
//! tables plus loin. Sinon, la recherche consulte les tables de résultat
//! (WDL) dans l'arbre, après chaque prise ou coup de pion qui mène à une
//! position assez simple : un gain ou une perte connus coupent la recherche.
//!
//! # Nulles
//!
//! Une position déjà rencontrée (dans la partie ou dans l'arbre) vaut nulle dès
//! sa première répétition : si elle se répète une fois, elle peut se répéter
//! encore. La règle des 50 coups vaut nulle aussi, sauf si le coup qui
//! l'atteint donne mat.

pub mod ordering;
pub mod see;
pub mod tt;

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use crate::board::Board;
use crate::clock::Instant;
use crate::eval::{self, Value};
use crate::movegen::{generate_legal_moves, generate_tactical_moves, has_legal_moves};
use crate::moves::{Move, MoveList};
use crate::nnue::{self, Network, NnueStack};
use crate::syzygy::{Tablebases, MAX_DTZ};
use crate::timeman;
use ordering::{
    is_tactical, ContinuationHistory, History, HistoryView, Killers, MovePicker, PieceTo,
    NO_KILLERS,
};
use see::{captured_value, see_ge};
use tt::{Bound, TranspositionTable, DEFAULT_HASH_MB};

/// Profondeur maximale de l'arbre, en demi-coups depuis la racine
/// (quiescence comprise).
pub const MAX_PLY: usize = 128;

/// Profondeur de recherche maximale acceptée par [`Searcher::search`].
pub const MAX_DEPTH: u32 = MAX_PLY as u32 - 1;

/// Nombre maximal de fils de recherche (option UCI `Threads`).
pub const MAX_THREADS: usize = 256;

/// Borne supérieure de tous les scores.
pub const INFINITY: Value = 32_000;

/// Score d'un mat immédiat (le camp au trait mate maintenant).
pub const MATE: Value = 31_000;

/// Tout score au-delà (en valeur absolue) est un score de mat.
pub const MATE_BOUND: Value = MATE - MAX_PLY as Value;

/// Score d'une nulle.
pub const DRAW: Value = 0;

/// Score du camp qui mate en `ply` demi-coups.
#[inline]
pub const fn mate_in(ply: usize) -> Value {
    MATE - ply as Value
}

/// Score du camp maté en `ply` demi-coups.
#[inline]
pub const fn mated_in(ply: usize) -> Value {
    -MATE + ply as Value
}

/// Vrai si `score` annonce un mat, pour l'un ou l'autre camp.
#[inline]
pub fn is_mate_score(score: Value) -> bool {
    score.abs() >= MATE_BOUND
}

/// Score d'une position gagnée selon les tables de finales, atteinte à la
/// racine : au-dessus de toute évaluation, au-dessous de tout mat. Comme
/// pour les mats, on retranche la distance à la racine, pour préférer le
/// chemin le plus court vers le gain.
pub const TB_WIN: Value = MATE_BOUND - 1;

/// Tout score au-delà (en valeur absolue) est un gain ou une perte sûrs :
/// selon les tables, ou par un mat.
pub const TB_WIN_BOUND: Value = TB_WIN - MAX_PLY as Value;

// L'évaluation du réseau n'atteint pas les scores sûrs (l'évaluation
// classique, bornée par le matériel, en reste encore plus loin).
const _: () = assert!(TB_WIN_BOUND > nnue::MAX_EVAL);

/// Vrai si `score` annonce un résultat sûr : mat, ou gain ou perte selon les
/// tables de finales.
#[inline]
pub fn is_decisive(score: Value) -> bool {
    score.abs() >= TB_WIN_BOUND
}

/// Score au format UCI : `cp <centipions>`, ou `mate <coups>` pour un mat
/// (coups entiers, négatif quand le camp au trait est maté). Un gain selon
/// les tables de finales s'affiche comme Stockfish l'affiche : 20 000
/// centipions, moins sa distance en demi-coups.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct UciScore(pub Value);

impl fmt::Display for UciScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let score = self.0;
        if score >= MATE_BOUND {
            // Mat en n demi-coups (n impair) : (n + 1) / 2 coups.
            write!(f, "mate {}", (MATE - score + 1) / 2)
        } else if score <= -MATE_BOUND {
            // Maté en n demi-coups (n pair) : n / 2 coups ; « mate 0 » quand
            // le camp au trait est déjà maté.
            write!(f, "mate {}", -((MATE + score) / 2))
        } else if score >= TB_WIN_BOUND {
            write!(f, "cp {}", 20_000 - (TB_WIN - score))
        } else if score <= -TB_WIN_BOUND {
            write!(f, "cp {}", -20_000 + (TB_WIN + score))
        } else {
            write!(f, "cp {score}")
        }
    }
}

/// Résultat d'une recherche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    /// Meilleur coup trouvé ; `None` s'il n'y a aucun coup légal (mat ou pat).
    pub best_move: Option<Move>,
    /// Score de la position, du point de vue du camp au trait.
    pub score: Value,
    /// Profondeur de la recherche, en demi-coups.
    pub depth: u32,
    /// Profondeur sélective : le demi-coup le plus éloigné de la racine
    /// atteint pendant cette itération, quiescence comprise.
    pub seldepth: u32,
    /// Nombre de nœuds visités (positions atteintes, feuilles comprises),
    /// toutes profondeurs confondues, par tous les fils. Les fils auxiliaires
    /// publient leur compte tous les 1024 nœuds : le total est à quelques
    /// milliers de nœuds près.
    pub nodes: u64,
    /// Temps écoulé depuis le début de la recherche.
    pub elapsed: Duration,
    /// Remplissage de la table de transposition, en pour mille.
    pub hashfull: u32,
    /// Positions trouvées dans les tables de finales, par tous les fils.
    pub tb_hits: u64,
    /// Variante principale : la suite de coups attendue des deux camps.
    pub pv: Vec<Move>,
    /// Recherche à plusieurs variantes ([`Limits::multipv`] au-delà de 1) :
    /// toutes les variantes trouvées, de la meilleure à la moins bonne (la
    /// première est `score` et `pv`). Vide avec une seule variante.
    pub lines: Vec<PvLine>,
}

/// Une variante d'une recherche à plusieurs variantes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvLine {
    /// Score de la variante, du point de vue du camp au trait.
    pub score: Value,
    /// Ses coups, à partir de la racine.
    pub pv: Vec<Move>,
}

impl SearchResult {
    /// Nœuds par seconde (0 si le temps écoulé est nul).
    pub fn nps(&self) -> u64 {
        match self.elapsed.as_nanos() {
            0 => 0,
            nanos => (u128::from(self.nodes) * 1_000_000_000 / nanos) as u64,
        }
    }

    /// Ligne `info` du protocole UCI décrivant ce résultat. Le champ `pv` est
    /// omis s'il n'y a aucun coup (mat ou pat), le champ `tbhits` si aucune
    /// position n'a été trouvée dans les tables de finales.
    pub fn uci_info(&self) -> String {
        self.info_line(None, self.score, &self.pv)
    }

    /// Lignes `info` du protocole UCI : une par variante (avec son rang,
    /// `multipv 1`, `multipv 2`…) dans une recherche à plusieurs variantes,
    /// sinon la seule [`SearchResult::uci_info`].
    pub fn uci_infos(&self) -> Vec<String> {
        if self.lines.is_empty() {
            return vec![self.uci_info()];
        }
        self.lines
            .iter()
            .enumerate()
            .map(|(index, line)| self.info_line(Some(index + 1), line.score, &line.pv))
            .collect()
    }

    fn info_line(&self, multipv: Option<usize>, score: Value, pv: &[Move]) -> String {
        // L'écriture dans une `String` n'échoue jamais.
        let mut line = format!("info depth {} seldepth {}", self.depth, self.seldepth);
        if let Some(rank) = multipv {
            let _ = write!(line, " multipv {rank}");
        }
        let _ = write!(
            line,
            " score {} nodes {} nps {} hashfull {}",
            UciScore(score),
            self.nodes,
            self.nps(),
            self.hashfull,
        );
        if self.tb_hits > 0 {
            let _ = write!(line, " tbhits {}", self.tb_hits);
        }
        let _ = write!(line, " time {}", self.elapsed.as_millis());
        if !pv.is_empty() {
            line.push_str(" pv");
            for mv in pv {
                let _ = write!(line, " {mv}");
            }
        }
        line
    }
}

/// Limites d'une recherche lancée par [`Searcher::think`]. Sans aucune limite,
/// la recherche ne s'arrête que sur ordre (voir [`Searcher::stop_flag`]), sur
/// un mat ou à la profondeur [`MAX_DEPTH`]. La limite de nœuds compte les
/// nœuds de tous les fils.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// Profondeur maximale, en demi-coups.
    pub depth: Option<u32>,
    /// Nombre maximal de nœuds.
    pub nodes: Option<u64>,
    /// Passé ce délai, aucune nouvelle profondeur n'est commencée.
    pub soft_time: Option<Duration>,
    /// Passé ce délai, la profondeur en cours est interrompue.
    pub hard_time: Option<Duration>,
    /// La borne souple s'adapte à la stabilité du meilleur coup et aux
    /// baisses de score (voir [`crate::timeman::soft_scale`]), sans jamais
    /// dépasser la borne ferme : vrai pour un budget tiré de la pendule.
    pub adaptive_time: bool,
    /// Coups à examiner à la racine ; vide (ou sans aucun coup légal) : tous.
    pub search_moves: Vec<Move>,
    /// Nombre de variantes à chercher, chacune avec un premier coup
    /// différent (option UCI `MultiPV`) ; 0 compte comme 1. Chaque variante
    /// coûte une recherche de la racine : la recherche va moins loin.
    pub multipv: usize,
}

/// Table triangulaire des variantes principales : la ligne `ply` contient la
/// meilleure suite trouvée depuis le nœud courant de profondeur `ply`.
struct PvTable {
    moves: [[Move; MAX_PLY]; MAX_PLY],
    len: [usize; MAX_PLY],
}

impl PvTable {
    fn new() -> PvTable {
        PvTable {
            moves: [[Move::NULL; MAX_PLY]; MAX_PLY],
            len: [0; MAX_PLY],
        }
    }

    #[inline]
    fn clear(&mut self, ply: usize) {
        self.len[ply] = 0;
    }

    /// La variante du nœud `ply` devient `mv` suivi de la variante de l'enfant.
    #[inline]
    fn update(&mut self, ply: usize, mv: Move) {
        let child_len = self.len[ply + 1];
        let (parents, children) = self.moves.split_at_mut(ply + 1);
        let line = &mut parents[ply];
        line[0] = mv;
        line[1..=child_len].copy_from_slice(&children[0][..child_len]);
        self.len[ply] = child_len + 1;
    }

    fn line(&self, ply: usize) -> &[Move] {
        &self.moves[ply][..self.len[ply]]
    }
}

/// Le temps n'est consulté que tous les `TIME_CHECK_INTERVAL` nœuds :
/// `Instant::now` coûte bien plus cher que la visite d'un nœud.
const TIME_CHECK_INTERVAL: u64 = 1024;

/// Un résultat des tables de finales est enregistré dans la table de
/// transposition comme celui d'une recherche plus profonde de
/// `TB_DEPTH_BONUS` demi-coups : il vaut mieux qu'une recherche ordinaire.
const TB_DEPTH_BONUS: u32 = 6;

/// Profondeur minimale pour tenter l'élagage par coup nul.
const NULL_MOVE_MIN_DEPTH: u32 = 3;

/// Profondeur minimale pour réduire les coups tardifs.
const LMR_MIN_DEPTH: u32 = 3;

/// Nombre de coups cherchés à pleine profondeur avant de réduire les suivants.
const LMR_MIN_MOVES: usize = 3;

/// Réduction de profondeur du coup tranquille n° `move_number` (compté à
/// partir de 1) d'un nœud de profondeur `depth` : `0,75 + ln(depth) ×
/// ln(move_number) / 2,25` demi-coups, arrondi vers le bas, un de moins sur
/// la variante principale. Elle grandit lentement avec la profondeur et le
/// rang du coup, et laisse toujours au moins un demi-coup à chercher.
fn late_move_reduction(depth: u32, move_number: usize, pv_node: bool) -> u32 {
    static TABLE: OnceLock<[[u8; 64]; 64]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [[0; 64]; 64];
        for (depth, row) in table.iter_mut().enumerate().skip(1) {
            for (number, reduction) in row.iter_mut().enumerate().skip(1) {
                let ln = |x: usize| (x as f64).ln();
                *reduction = (0.75 + ln(depth) * ln(number) / 2.25) as u8;
            }
        }
        table
    });
    let reduction = u32::from(table[(depth as usize).min(63)][move_number.min(63)]);
    let reduction = if pv_node {
        reduction.saturating_sub(1)
    } else {
        reduction
    };
    reduction.min(depth.saturating_sub(2))
}

/// Réduction de l'élagage par coup nul, demi-coup du coup nul compris :
/// 3 demi-coups, un de plus tous les 5 demi-coups de profondeur, et un de
/// plus par tranche de 256 centipions d'avance de l'évaluation sur bêta
/// (3 au plus). Plus la position paraît sûre, plus la vérification peut être
/// superficielle.
fn null_move_reduction(depth: u32, margin: Value) -> u32 {
    3 + depth / 5 + (margin / 256).clamp(0, 3) as u32
}

/// Évaluation statique absente : le camp au trait est en échec.
const NO_EVAL: Value = -INFINITY;

/// Élagage des positions trop belles : profondeur maximale, et marge par
/// demi-coup restant.
const RFP_MAX_DEPTH: u32 = 8;
const RFP_MARGIN: Value = 75;

/// Élagage des coups tranquilles sans espoir : profondeur maximale, marge de
/// base et marge par demi-coup restant.
const FUTILITY_MAX_DEPTH: u32 = 6;
const FUTILITY_BASE: Value = 90;
const FUTILITY_MARGIN: Value = 60;

/// Élagage des coups tranquilles tardifs : profondeur maximale.
const LMP_MAX_DEPTH: u32 = 8;

/// Élagage des coups qui perdent du matériel : profondeur maximale, et perte
/// tolérée par demi-coup restant (coups tranquilles) ou par carré de la
/// profondeur restante (prises).
const SEE_PRUNING_MAX_DEPTH: u32 = 8;
const SEE_QUIET_MARGIN: Value = 64;
const SEE_TACTICAL_MARGIN: Value = 20;

/// Quiescence : marge ajoutée à la valeur de la pièce prise, en deçà de
/// laquelle la prise ne peut pas ramener le score jusqu'à alpha.
const DELTA_MARGIN: Value = 200;

/// Fenêtre d'aspiration : profondeur à partir de laquelle la racine est
/// cherchée dans une fenêtre étroite, demi-largeur initiale de la fenêtre, et
/// demi-largeur au-delà de laquelle la fenêtre redevient complète.
const ASPIRATION_MIN_DEPTH: u32 = 4;
const ASPIRATION_WINDOW: Value = 20;
const ASPIRATION_MAX_WINDOW: Value = 1000;

/// Profondeur minimale pour réduire d'un demi-coup un nœud que la table ne
/// connaît pas (« internal iterative reduction »).
const IIR_MIN_DEPTH: u32 = 4;

/// Extension singulière : profondeur minimale du nœud, et marge sous le score
/// de la table, par demi-coup de profondeur, que les autres coups doivent
/// atteindre pour que le coup de la table ne soit pas « singulier ».
const SINGULAR_MIN_DEPTH: u32 = 8;
const SINGULAR_MARGIN: Value = 2;

/// Extension double : marge supplémentaire sous laquelle les autres coups
/// doivent rester pour que le coup de la table soit cherché deux demi-coups
/// plus loin, et nombre de ces extensions doubles au plus sur une ligne.
const DOUBLE_EXTENSION_MARGIN: Value = 15;
const MAX_DOUBLE_EXTENSIONS: u32 = 6;

/// Note d'historique qui vaut un demi-coup de réduction en plus (note
/// négative) ou en moins (note positive), dans la limite de deux.
const LMR_HISTORY_STEP: i32 = 8192;

/// Nombre de coups tranquilles examinés à la profondeur `depth` avant
/// d'élaguer les suivants : `(3 + depth²) / 2`, le double quand
/// l'évaluation s'améliore.
fn late_move_pruning_threshold(depth: u32, improving: bool) -> usize {
    let count = (3 + depth * depth) as usize;
    if improving {
        count
    } else {
        count / 2
    }
}

/// Fonction d'évaluation des feuilles de la recherche.
#[derive(Clone, Copy)]
pub enum Evaluator {
    /// Évaluation classique, terme par terme ([`crate::eval`]).
    Classic,
    /// Réseau de neurones ([`crate::nnue`]), mis à jour à chaque coup.
    Network(&'static Network),
}

impl Evaluator {
    /// Le réseau intégré à l'exécutable.
    pub fn embedded() -> Evaluator {
        Evaluator::Network(nnue::network())
    }

    /// Évaluation de `board`, du point de vue du camp au trait, calculée
    /// entièrement (sans mise à jour incrémentale). La sortie du réseau est
    /// complétée des connaissances de finale de l'évaluation classique.
    pub fn evaluate(&self, board: &Board) -> Value {
        match self {
            Evaluator::Classic => eval::evaluate(board),
            Evaluator::Network(net) => eval::with_endgame_knowledge(board, || net.evaluate(board)),
        }
    }
}

impl fmt::Debug for Evaluator {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Evaluator::Classic => write!(f, "Classic"),
            Evaluator::Network(_) => write!(f, "Network"),
        }
    }
}

/// Moteur de recherche. Il conserve d'une recherche à l'autre sa table de
/// transposition et, pour chaque fil, ses historiques (coups tranquilles et
/// suites de coups) : au coup suivant d'une partie, l'ordre des coups profite
/// de ce que les recherches précédentes ont appris. Les coups killers, liés
/// au nombre de demi-coups depuis la racine, repartent de zéro à chaque
/// recherche. [`Searcher::clear`] oublie tout, pour une nouvelle partie.
pub struct Searcher {
    tt: TranspositionTable,
    /// Historiques de chaque fil, gardés d'une recherche à l'autre (vides
    /// avant la première recherche, ou après [`Searcher::clear`]).
    histories: Vec<Histories>,
    /// Nombre de fils de recherche, fil principal compris.
    threads: usize,
    evaluator: Evaluator,
    /// Élagage par coup nul, réduction des coups tardifs, élagages près de
    /// l'horizon, extension des échecs et réduction des nœuds inconnus : ils
    /// ne garantissent pas le score exact à une profondeur donnée. Les tests
    /// les désactivent pour comparer la recherche à un minimax.
    null_move_pruning: bool,
    late_move_reductions: bool,
    forward_pruning: bool,
    extensions: bool,
    /// Tables de finales (option `SyzygyPath`), et réglages de leur
    /// consultation.
    tablebases: Option<Arc<Tablebases>>,
    syzygy: SyzygySettings,
    /// Ordre d'arrêt, partagé avec le fil qui lit les commandes UCI.
    stop: Arc<AtomicBool>,
}

/// Réglages de la consultation des tables de finales, sous les noms des
/// options UCI de Stockfish, que les interfaces connaissent.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SyzygySettings {
    /// Profondeur restante minimale pour consulter les tables dans l'arbre,
    /// quand la position a autant de pièces que la limite
    /// (`SyzygyProbeDepth`).
    pub probe_depth: u32,
    /// Nombre maximal de pièces, rois compris, des positions consultées
    /// (`SyzygyProbeLimit`).
    pub probe_limit: usize,
    /// La règle des 50 coups s'applique (`Syzygy50MoveRule`) : un gain
    /// qu'elle annule ne vaut guère plus qu'une nulle.
    pub rule50: bool,
}

impl Default for SyzygySettings {
    fn default() -> SyzygySettings {
        SyzygySettings {
            probe_depth: 1,
            probe_limit: 7,
            rule50: true,
        }
    }
}

/// Score de la racine d'après le rang de ses meilleurs coups dans les
/// tables (voir [`Tablebases::rank_root_moves`]) : un gain sûr vaut
/// [`TB_WIN`] ; un gain que la règle des 50 coups annule vaut de 1 à 49
/// centipions, d'autant plus qu'il est proche ; de même pour les pertes.
fn tablebase_score(rank: i32, by_dtz: bool, rule50: bool) -> Value {
    if !by_dtz {
        // Classement par le seul résultat.
        return match rank {
            rank if rank >= MAX_DTZ => TB_WIN,
            rank if rank > 0 => {
                if rule50 {
                    DRAW + 2
                } else {
                    TB_WIN
                }
            }
            0 => DRAW,
            rank if rank > -MAX_DTZ => {
                if rule50 {
                    DRAW - 2
                } else {
                    -TB_WIN
                }
            }
            _ => -TB_WIN,
        };
    }
    let bound = if rule50 { MAX_DTZ / 2 - 100 } else { 1 };
    if rank >= bound {
        TB_WIN
    } else if rank > 0 {
        (rank - (MAX_DTZ / 2 - 200)).max(3) * 100 / 200
    } else if rank == 0 {
        DRAW
    } else if rank > -bound {
        (rank + (MAX_DTZ / 2 - 200)).min(-3) * 100 / 200
    } else {
        -TB_WIN
    }
}

impl Searcher {
    /// Moteur de recherche avec une table de transposition de
    /// [`DEFAULT_HASH_MB`] mégaoctets.
    pub fn new() -> Searcher {
        Searcher::with_hash_mb(DEFAULT_HASH_MB)
    }

    /// Moteur de recherche à un fil, avec le réseau intégré et une table de
    /// transposition de `mb` mégaoctets (0 : sans table).
    pub fn with_hash_mb(mb: usize) -> Searcher {
        Searcher {
            tt: TranspositionTable::new(mb),
            histories: Vec::new(),
            threads: 1,
            evaluator: Evaluator::embedded(),
            null_move_pruning: true,
            late_move_reductions: true,
            forward_pruning: true,
            extensions: true,
            tablebases: None,
            syzygy: SyzygySettings::default(),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Tables de finales à consulter (`None` : aucune).
    pub fn set_tablebases(&mut self, tablebases: Option<Arc<Tablebases>>) {
        self.tablebases = tablebases;
    }

    /// Réglages de la consultation des tables de finales.
    pub fn set_syzygy_settings(&mut self, settings: SyzygySettings) {
        self.syzygy = settings;
    }

    /// Change la taille de la table de transposition (qui est vidée).
    pub fn resize_hash(&mut self, mb: usize) -> Result<(), String> {
        self.tt.resize(mb)
    }

    /// Taille de la table de transposition, en entrées.
    pub fn hash_entries(&self) -> usize {
        self.tt.len()
    }

    /// Vide la table de transposition et oublie les historiques : nouvelle
    /// partie (`ucinewgame`), ou option UCI `Clear Hash`.
    pub fn clear(&mut self) {
        self.tt.clear();
        self.histories.clear();
    }

    /// Fixe le nombre de fils de recherche, ramené entre 1 et
    /// [`MAX_THREADS`].
    pub fn set_threads(&mut self, threads: usize) {
        self.threads = threads.clamp(1, MAX_THREADS);
    }

    /// Nombre de fils de recherche.
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Choisit l'évaluation des feuilles.
    pub fn set_evaluator(&mut self, evaluator: Evaluator) {
        self.evaluator = evaluator;
    }

    /// Évaluation des feuilles.
    pub fn evaluator(&self) -> Evaluator {
        self.evaluator
    }

    /// Ordre d'arrêt de [`Searcher::think`] : le passer à `true` (depuis un
    /// autre fil) interrompt la recherche, qui rend alors son meilleur
    /// résultat. C'est à l'appelant de le remettre à `false` avant une
    /// nouvelle recherche.
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    /// Cherche le meilleur coup de `board` jusqu'à la profondeur `depth`
    /// (ramenée entre 1 et [`MAX_DEPTH`]), sans limite de temps et sans tenir
    /// compte de l'ordre d'arrêt. Le plateau est rendu dans son état initial.
    pub fn search(&mut self, board: &mut Board, depth: u32) -> SearchResult {
        let limits = Limits {
            depth: Some(depth),
            ..Limits::default()
        };
        self.run(board, &limits, false, |_| {})
    }

    /// Recherche sous des limites : profondeurs 1, 2, 3… jusqu'à ce qu'une
    /// limite soit atteinte, que l'ordre d'arrêt soit donné ou qu'un mat soit
    /// établi. `report` reçoit le résultat de chaque profondeur ; la fonction
    /// renvoie le dernier.
    ///
    /// La profondeur 1 va toujours à son terme, quelles que soient les
    /// limites : il y a ainsi toujours un coup à jouer. Une profondeur
    /// interrompue compte si son premier coup (le meilleur de la profondeur
    /// précédente) a été entièrement cherché : tout coup qui l'a dépassé
    /// ensuite est meilleur, à une profondeur plus grande.
    pub fn think(
        &mut self,
        board: &mut Board,
        limits: &Limits,
        report: impl FnMut(&SearchResult),
    ) -> SearchResult {
        self.run(board, limits, true, report)
    }

    /// Lance la recherche, commune à [`Searcher::search`] et
    /// [`Searcher::think`] : le fil courant devient le fil principal, et les
    /// fils auxiliaires cherchent à ses côtés jusqu'à ce qu'il ait fini.
    fn run(
        &mut self,
        board: &mut Board,
        limits: &Limits,
        interruptible: bool,
        report: impl FnMut(&SearchResult),
    ) -> SearchResult {
        let start = Instant::now();
        self.tt.new_search();
        let threads = self.threads;
        let mut root_moves = root_moves(board, limits);

        // Tables de finales : jusqu'à combien de pièces les consulter dans
        // l'arbre, et à quelle profondeur. Si la racine y figure, seuls ses
        // meilleurs coups selon les tables sont cherchés ; avec les tables de
        // distance, le gain est alors assuré sans les consulter dans l'arbre.
        let tablebases = self.tablebases.as_deref();
        let mut tb_cardinality = 0;
        let mut tb_probe_depth = self.syzygy.probe_depth;
        let mut root_tb_score = None;
        let mut root_tb_hits = 0;
        if let Some(tables) = tablebases {
            tb_cardinality = self.syzygy.probe_limit;
            if tb_cardinality > tables.max_pieces() {
                tb_cardinality = tables.max_pieces();
                tb_probe_depth = 0;
            }
            let pieces = board.occupied().count_ones() as usize;
            let moves: Vec<Move> = root_moves.iter().copied().collect();
            let ranked = if pieces <= tb_cardinality {
                tables.rank_root_moves(board, &moves, self.syzygy.rule50)
            } else {
                None
            };
            if let Some((ranked, by_dtz)) = ranked {
                let best = ranked[0].rank;
                root_moves.clear();
                for ranked in ranked.iter().filter(|ranked| ranked.rank == best) {
                    root_moves.push(ranked.mv);
                }
                let score = tablebase_score(best, by_dtz, self.syzygy.rule50);
                root_tb_score = Some(score);
                root_tb_hits = moves.len() as u64;
                if by_dtz || score <= DRAW {
                    tb_cardinality = 0;
                }
            }
        }

        let shared = Shared {
            tt: &self.tt,
            stop: &self.stop,
            abort: AtomicBool::new(false),
            limits,
            root_moves,
            helper_nodes: (1..threads).map(|_| NodeCounter::default()).collect(),
            evaluator: self.evaluator,
            null_move_pruning: self.null_move_pruning,
            late_move_reductions: self.late_move_reductions,
            forward_pruning: self.forward_pruning,
            extensions: self.extensions,
            tablebases,
            tb_cardinality,
            tb_probe_depth,
            tb_rule50: self.syzygy.rule50,
            root_tb_score,
            tb_hits: NodeCounter(AtomicU64::new(root_tb_hits)),
            start,
        };
        // Chaque fil reprend les historiques qu'il avait à la recherche
        // précédente (des historiques vides pour un fil de plus), et les rend
        // à la fin.
        let mut histories = std::mem::take(&mut self.histories);
        histories.resize_with(threads, Histories::new);
        let mut histories = histories.into_iter();
        let main_histories = histories.next().expect("au moins un fil");
        if threads == 1 {
            let mut worker = Worker::new(&shared, 0, main_histories);
            let result = worker.iterate(board, interruptible, report);
            self.histories.push(worker.into_histories());
            return result;
        }
        let (result, histories) = thread::scope(|scope| {
            let helpers: Vec<_> = (1..threads)
                .zip(histories)
                .filter_map(|(index, histories)| {
                    let mut board = board.clone();
                    let shared = &shared;
                    // Si le système refuse un fil de plus, la recherche se
                    // fait simplement avec moins de fils.
                    thread::Builder::new()
                        .name(format!("search helper {index}"))
                        .spawn_scoped(scope, move || {
                            let mut worker = Worker::new(shared, index, histories);
                            worker.help(&mut board);
                            worker.into_histories()
                        })
                        .ok()
                })
                .collect();
            let mut worker = Worker::new(&shared, 0, main_histories);
            let result = worker.iterate(board, interruptible, report);
            shared.abort.store(true, Ordering::Relaxed);
            let mut histories = vec![worker.into_histories()];
            for helper in helpers {
                // Un fil qui a paniqué fait paniquer la recherche, comme si
                // la portée l'avait attendu elle-même.
                histories.push(
                    helper
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                );
            }
            (result, histories)
        });
        self.histories = histories;
        result
    }
}

/// Coups à examiner à la racine : ceux de `limits.search_moves` qui sont
/// légaux, ou tous les coups légaux s'il n'y en a aucun.
fn root_moves(board: &Board, limits: &Limits) -> MoveList {
    let legal = board.legal_moves();
    let mut moves = MoveList::new();
    for &mv in legal.iter() {
        if limits.search_moves.contains(&mv) {
            moves.push(mv);
        }
    }
    if moves.is_empty() {
        legal
    } else {
        moves
    }
}

/// Historiques d'un fil de recherche, gardés d'une recherche à l'autre (voir
/// [`Searcher`]).
struct Histories {
    history: History,
    continuation: ContinuationHistory,
}

impl Histories {
    fn new() -> Histories {
        Histories {
            history: History::new(),
            continuation: ContinuationHistory::new(),
        }
    }
}

/// Compteur seul sur sa ligne de cache (nœuds d'un fil auxiliaire,
/// consultations des tables de finales) : les fils qui écrivent dans des
/// compteurs voisins, ou lisent les champs voisins, ne se gênent pas.
#[derive(Default)]
#[repr(align(64))]
struct NodeCounter(AtomicU64);

/// Ce que les fils d'une même recherche partagent.
struct Shared<'a> {
    tt: &'a TranspositionTable,
    /// Ordre d'arrêt venu de l'extérieur (UCI).
    stop: &'a AtomicBool,
    /// Le fil principal a fini : les fils auxiliaires s'arrêtent.
    abort: AtomicBool,
    limits: &'a Limits,
    /// Coups examinés à la racine.
    root_moves: MoveList,
    /// Nœuds visités par chaque fil auxiliaire, tels qu'il les a publiés.
    helper_nodes: Vec<NodeCounter>,
    evaluator: Evaluator,
    null_move_pruning: bool,
    late_move_reductions: bool,
    forward_pruning: bool,
    extensions: bool,
    /// Tables de finales.
    tablebases: Option<&'a Tablebases>,
    /// Nombre de pièces jusqu'auquel les tables sont consultées dans l'arbre
    /// (0 : jamais), et profondeur restante minimale pour le faire à la limite.
    tb_cardinality: usize,
    tb_probe_depth: u32,
    /// La règle des 50 coups s'applique.
    tb_rule50: bool,
    /// Score de la racine selon les tables, quand elle y figure.
    root_tb_score: Option<Value>,
    /// Consultations des tables qui ont abouti, par tous les fils (seules
    /// sur leur ligne de cache, comme les nœuds des fils auxiliaires).
    tb_hits: NodeCounter,
    /// Début de la recherche.
    start: Instant,
}

/// Recherche menée par un fil : chaque fil a sa variante principale, ses
/// coups killers, ses historiques et ses compteurs.
struct Worker<'a> {
    shared: &'a Shared<'a>,
    tt: &'a TranspositionTable,
    stop: &'a AtomicBool,
    /// 0 pour le fil principal, 1, 2… pour les fils auxiliaires.
    index: usize,
    pv: Box<PvTable>,
    killers: Killers,
    history: History,
    /// Avec le réseau, sa pile d'accumulateurs ; `None` avec l'évaluation
    /// classique.
    nnue: Option<NnueStack<'static>>,
    null_move_pruning: bool,
    late_move_reductions: bool,
    forward_pruning: bool,
    extensions: bool,
    /// Historique des suites de coups.
    continuation: ContinuationHistory,
    /// Évaluation statique de chaque nœud de la ligne en cours, par
    /// demi-coup depuis la racine ([`NO_EVAL`] en échec).
    evals: [Value; MAX_PLY],
    /// Coup joué depuis chaque nœud de la ligne en cours (`None` pour un
    /// coup nul), vu par l'historique des suites.
    played: [Option<PieceTo>; MAX_PLY],
    /// Coup écarté de la recherche de chaque nœud de la ligne en cours :
    /// le coup de la table, pendant la recherche qui teste s'il est
    /// singulier.
    excluded: [Option<Move>; MAX_PLY],
    /// Extensions doubles sur la ligne en cours.
    double_extensions: u32,
    /// Profondeur de l'itération en cours.
    root_depth: u32,
    /// Score de la dernière itération achevée, centre de la fenêtre
    /// d'aspiration de la suivante.
    previous_score: Option<Value>,
    nodes: u64,
    seldepth: usize,
    /// Meilleur coup de l'itération précédente, essayé en premier.
    root_best: Option<Move>,
    /// Score du meilleur coup de la racine déjà entièrement cherché.
    root_score: Value,
    /// Recherche à plusieurs variantes : coups de la racine écartés, ceux
    /// des variantes déjà trouvées à cette profondeur.
    root_excluded: MoveList,
    /// Recherche à plusieurs variantes : pour chaque rang de variante, le
    /// score de la dernière itération achevée (centre de sa fenêtre
    /// d'aspiration).
    line_scores: Vec<Option<Value>>,
    /// Vrai dès que la recherche en cours doit s'interrompre.
    stopped: bool,
    /// Faux tant que la recherche ne doit pas être interrompue.
    interruptible: bool,
    node_limit: u64,
    deadline: Option<Instant>,
    /// Fil principal : nœuds des fils auxiliaires au dernier relevé.
    helper_nodes: u64,
}

impl<'a> Worker<'a> {
    /// Fil `index` (0 pour le fil principal) d'une recherche, avec les
    /// historiques `histories`. Seul le fil principal tient compte des
    /// limites de nœuds et de temps ; les fils auxiliaires s'arrêtent avec
    /// lui, ou sur ordre d'arrêt.
    fn new(shared: &'a Shared<'a>, index: usize, histories: Histories) -> Worker<'a> {
        let main = index == 0;
        Worker {
            shared,
            tt: shared.tt,
            stop: shared.stop,
            index,
            pv: Box::new(PvTable::new()),
            killers: Killers::new(),
            history: histories.history,
            nnue: match shared.evaluator {
                Evaluator::Classic => None,
                Evaluator::Network(net) => Some(NnueStack::new(net)),
            },
            null_move_pruning: shared.null_move_pruning,
            late_move_reductions: shared.late_move_reductions,
            forward_pruning: shared.forward_pruning,
            extensions: shared.extensions,
            continuation: histories.continuation,
            evals: [NO_EVAL; MAX_PLY],
            played: [None; MAX_PLY],
            excluded: [None; MAX_PLY],
            double_extensions: 0,
            root_depth: 0,
            previous_score: None,
            nodes: 0,
            seldepth: 0,
            root_best: None,
            root_score: -INFINITY,
            root_excluded: MoveList::new(),
            line_scores: Vec::new(),
            stopped: false,
            interruptible: !main,
            node_limit: match shared.limits.nodes {
                Some(nodes) if main => nodes,
                _ => u64::MAX,
            },
            deadline: match shared.limits.hard_time {
                Some(time) if main => Some(shared.start + time),
                _ => None,
            },
            helper_nodes: 0,
        }
    }

    /// Les historiques du fil, à garder pour la recherche suivante.
    fn into_histories(self) -> Histories {
        Histories {
            history: self.history,
            continuation: self.continuation,
        }
    }

    /// Approfondissement itératif du fil principal : profondeurs 1, 2, 3…
    /// jusqu'à une limite, l'ordre d'arrêt ou un mat établi (voir
    /// [`Searcher::think`]).
    fn iterate(
        &mut self,
        board: &mut Board,
        interruptible: bool,
        mut report: impl FnMut(&SearchResult),
    ) -> SearchResult {
        let limits = self.shared.limits;
        let max_depth = limits.depth.unwrap_or(MAX_DEPTH).clamp(1, MAX_DEPTH);
        // Autant de variantes que demandé, dans la limite des coups à chercher.
        let count = limits.multipv.clamp(1, self.shared.root_moves.len().max(1));
        self.line_scores = vec![None; count];

        let mut lines: Vec<PvLine> = Vec::new();
        let mut best: Option<SearchResult> = None;
        // Profondeurs achevées de suite avec le même meilleur coup.
        let mut stability = 0;
        for depth in 1..=max_depth {
            self.interruptible = interruptible && depth > 1;
            lines = self.search_lines(board, depth, count, &lines);
            let Some(first) = lines.first() else {
                break; // interrompue avant d'avoir fini son premier coup
            };
            let result = SearchResult {
                best_move: first.pv.first().copied(),
                score: first.score,
                depth,
                seldepth: self.seldepth as u32,
                nodes: self.total_nodes(),
                elapsed: self.shared.start.elapsed(),
                hashfull: self.tt.hashfull(),
                tb_hits: self.shared.tb_hits.0.load(Ordering::Relaxed),
                pv: first.pv.clone(),
                lines: if count > 1 { lines.clone() } else { Vec::new() },
            };
            report(&result);
            let interrupted = self.stopped;
            // Plus rien à chercher : aucun coup, ou un mat établi (dans chaque
            // variante, s'il y en a plusieurs). Un score de mat est prouvé par
            // une suite de coups forcée : le mat trouvé est sûr, même si les
            // réductions ont pu en cacher un plus court.
            let settled =
                result.best_move.is_none() || lines.iter().all(|line| is_mate_score(line.score));
            // Un seul coup légal : inutile de consommer le temps de la pendule.
            let forced = self.shared.root_moves.len() == 1 && limits.soft_time.is_some();
            // Borne souple, adaptée à la recherche avec une pendule.
            let previous = best.as_ref();
            if previous.is_some_and(|previous| previous.best_move == result.best_move) {
                stability += 1;
            } else {
                stability = 0;
            }
            let soft = limits.soft_time.map(|soft| {
                if !limits.adaptive_time {
                    return soft;
                }
                let drop = match previous {
                    Some(previous)
                        if !is_decisive(previous.score) && !is_decisive(result.score) =>
                    {
                        previous.score - result.score
                    }
                    _ => 0,
                };
                let soft = soft.mul_f64(timeman::soft_scale(stability, drop));
                limits.hard_time.map_or(soft, |hard| soft.min(hard))
            });
            let out_of_time = soft.is_some_and(|soft| self.shared.start.elapsed() >= soft);
            best = Some(result);
            if interrupted || settled || forced || out_of_time {
                break;
            }
        }
        best.expect("la profondeur 1 va toujours à son terme")
    }

    /// Les `count` meilleures variantes de la racine à la profondeur `depth`,
    /// chacune avec un premier coup différent : la racine est cherchée une
    /// fois par variante, sans les premiers coups des variantes déjà
    /// trouvées. Chaque recherche part du coup de même rang à l'itération
    /// précédente (`previous`), et de sa fenêtre d'aspiration.
    ///
    /// Les variantes sont rendues de la meilleure à la moins bonne. Si la
    /// racine figure dans les tables de finales, leur verdict fait foi, sauf
    /// mat trouvé. Interrompue, la recherche garde les variantes trouvées
    /// (aucune si le premier coup de la première n'a pas été entièrement
    /// cherché), complétées par celles de l'itération précédente.
    fn search_lines(
        &mut self,
        board: &mut Board,
        depth: u32,
        count: usize,
        previous: &[PvLine],
    ) -> Vec<PvLine> {
        let mut lines: Vec<PvLine> = Vec::with_capacity(count);
        let mut seldepth = 0;
        self.root_excluded.clear();
        for index in 0..count {
            self.previous_score = self.line_scores[index];
            self.root_best = previous
                .get(index)
                .and_then(|line| line.pv.first().copied());
            let searched = self.search_root(board, depth);
            seldepth = seldepth.max(self.seldepth);
            let Some(score) = searched else {
                break;
            };
            self.line_scores[index] = self.previous_score;
            let pv = self.pv.line(0).to_vec();
            let score = match self.shared.root_tb_score {
                Some(tb_score) if !is_mate_score(score) => tb_score,
                _ => score,
            };
            if let Some(&mv) = pv.first() {
                self.root_excluded.push(mv);
            }
            lines.push(PvLine { score, pv });
            if self.stopped {
                break;
            }
        }
        self.root_excluded.clear();
        self.seldepth = seldepth;
        // Tri stable : à score égal, l'ordre de la recherche.
        lines.sort_by_key(|line| Reverse(line.score));
        if !lines.is_empty() {
            for line in previous {
                if lines.len() >= count {
                    break;
                }
                if lines
                    .iter()
                    .all(|found| found.pv.first() != line.pv.first())
                {
                    lines.push(line.clone());
                }
            }
        }
        lines
    }

    /// Approfondissement itératif d'un fil auxiliaire : il ne rend compte de
    /// rien, il remplit la table jusqu'à l'arrêt du fil principal.
    fn help(&mut self, board: &mut Board) {
        let max_depth = self
            .shared
            .limits
            .depth
            .unwrap_or(MAX_DEPTH)
            .clamp(1, MAX_DEPTH);
        for depth in 1..=max_depth {
            if self.search_root(board, depth).is_none() || self.stopped {
                break;
            }
            self.root_best = self.pv.line(0).first().copied();
        }
        self.publish_nodes();
    }

    /// Recherche de la racine à la profondeur `depth` ; renvoie son score.
    /// Si elle est interrompue, le score est celui du meilleur des coups
    /// entièrement cherchés (`None` s'il n'y en a aucun), et la variante
    /// principale est la sienne.
    ///
    /// À partir de la profondeur [`ASPIRATION_MIN_DEPTH`], la recherche part
    /// d'une fenêtre étroite autour du score de l'itération précédente
    /// (fenêtre d'aspiration) : le score bouge peu d'une profondeur à
    /// l'autre, et une fenêtre étroite coupe davantage. Si le score en sort,
    /// la fenêtre s'élargit de ce côté et la recherche recommence.
    fn search_root(&mut self, board: &mut Board, depth: u32) -> Option<Value> {
        self.seldepth = 0;
        self.root_depth = depth;
        let mut window = ASPIRATION_WINDOW;
        let (mut alpha, mut beta) = match self.previous_score {
            Some(score) if depth >= ASPIRATION_MIN_DEPTH && !is_decisive(score) => {
                (score - window, score + window)
            }
            _ => (-INFINITY, INFINITY),
        };
        loop {
            self.root_score = -INFINITY;
            if let Some(stack) = &mut self.nnue {
                stack.reset(board);
            }
            let score = self.negamax(board, depth, 0, alpha, beta);
            if self.stopped {
                return (!self.pv.line(0).is_empty()).then_some(self.root_score);
            }
            if score <= alpha {
                // Sous la fenêtre : alpha recule, bêta se rapproche.
                beta = (alpha + beta) / 2;
                alpha = (score - window).max(-INFINITY);
            } else if score >= beta {
                beta = (score + window).min(INFINITY);
            } else {
                self.previous_score = Some(score);
                return Some(score);
            }
            window += window / 2;
            if window > ASPIRATION_MAX_WINDOW || is_decisive(score) {
                alpha = -INFINITY;
                beta = INFINITY;
            }
        }
    }

    /// Nœuds visités par tous les fils.
    fn total_nodes(&self) -> u64 {
        let helpers: u64 = self
            .shared
            .helper_nodes
            .iter()
            .map(|counter| counter.0.load(Ordering::Relaxed))
            .sum();
        self.nodes + helpers
    }

    /// Fil auxiliaire : publie son nombre de nœuds pour le fil principal.
    fn publish_nodes(&self) {
        self.shared.helper_nodes[self.index - 1]
            .0
            .store(self.nodes, Ordering::Relaxed);
    }

    /// Vrai si la recherche doit s'interrompre : ordre d'arrêt, limite de
    /// nœuds ou délai dépassé pour le fil principal ; ordre d'arrêt ou fin du
    /// fil principal pour un fil auxiliaire.
    #[inline]
    fn should_stop(&mut self) -> bool {
        if !self.interruptible || self.stopped {
            return self.stopped;
        }
        let periodic = self.nodes % TIME_CHECK_INTERVAL == 0;
        if self.index > 0 {
            if periodic {
                self.publish_nodes();
            }
            self.stopped =
                self.stop.load(Ordering::Relaxed) || self.shared.abort.load(Ordering::Relaxed);
            return self.stopped;
        }
        self.stopped = self.stop.load(Ordering::Relaxed)
            || self.nodes + self.helper_nodes >= self.node_limit
            || (periodic && self.periodic_check());
        self.stopped
    }

    /// Fil principal, tous les [`TIME_CHECK_INTERVAL`] nœuds : relève les
    /// nœuds des fils auxiliaires et renvoie vrai si le délai est dépassé.
    fn periodic_check(&mut self) -> bool {
        if !self.shared.helper_nodes.is_empty() {
            self.helper_nodes = self.total_nodes() - self.nodes;
        }
        self.deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
    }

    /// Joue `mv`, en l'annonçant d'abord à la pile du réseau.
    #[inline]
    fn make_move(&mut self, board: &mut Board, mv: Move) {
        if let Some(stack) = &mut self.nnue {
            stack.push(board, mv);
        }
        board.make_move(mv);
    }

    /// Annule `mv`, le dernier coup joué.
    #[inline]
    fn unmake_move(&mut self, board: &mut Board, mv: Move) {
        board.unmake_move(mv);
        if let Some(stack) = &mut self.nnue {
            stack.pop();
        }
    }

    /// Passe le tour.
    #[inline]
    fn make_null_move(&mut self, board: &mut Board) {
        if let Some(stack) = &mut self.nnue {
            stack.push_null();
        }
        board.make_null_move();
    }

    /// Annule le coup nul.
    #[inline]
    fn unmake_null_move(&mut self, board: &mut Board) {
        board.unmake_null_move();
        if let Some(stack) = &mut self.nnue {
            stack.pop();
        }
    }

    /// Les deux derniers coups de la ligne qui mène au nœud `ply`, le plus
    /// récent d'abord (`None` avant la racine ou pour un coup nul).
    #[inline]
    fn previous_moves(&self, ply: usize) -> [Option<PieceTo>; 2] {
        let played = |back: usize| ply.checked_sub(back).and_then(|ply| self.played[ply]);
        [played(1), played(2)]
    }

    /// Ce que les historiques disent des coups tranquilles du nœud `ply`.
    #[inline]
    fn history_view(&self, ply: usize) -> HistoryView<'_> {
        HistoryView {
            history: &self.history,
            continuation: &self.continuation,
            previous: self.previous_moves(ply),
        }
    }

    /// Évaluation statique de la position courante, du point de vue du camp
    /// au trait : la même que [`Evaluator::evaluate`], plus vite.
    #[inline]
    fn evaluate(&mut self, board: &Board) -> Value {
        match &mut self.nnue {
            Some(stack) => eval::with_endgame_knowledge(board, || stack.evaluate(board)),
            None => eval::evaluate(board),
        }
    }

    /// Consulte les tables de finales hors de la racine, juste après un coup
    /// qui remet le compteur des 50 coups à zéro : les tables supposent un
    /// compteur nul. Renvoie le score de la position et sa nature : un gain
    /// vaut `TB_WIN - ply` (borne inférieure : un mat ferait mieux), une
    /// perte `-TB_WIN + ply` (borne supérieure), une nulle 0. Avec la règle
    /// des 50 coups, un gain qu'elle annule vaut 2, une perte qu'elle sauve
    /// -2 : presque des nulles.
    ///
    /// À la limite de pièces, les tables ne sont consultées qu'à partir de la
    /// profondeur restante `SyzygyProbeDepth`.
    fn probe_tablebases(
        &self,
        board: &mut Board,
        depth: u32,
        ply: usize,
    ) -> Option<(Value, Bound)> {
        let shared = self.shared;
        let tables = shared.tablebases?;
        let pieces = board.occupied().count_ones() as usize;
        if ply == 0
            || pieces > shared.tb_cardinality
            || (pieces == shared.tb_cardinality && depth < shared.tb_probe_depth)
            || board.halfmove_clock() != 0
            || !board.castling_rights().is_empty()
        {
            return None;
        }
        let wdl = tables.probe_wdl(board)? as Value;
        shared.tb_hits.0.fetch_add(1, Ordering::Relaxed);
        let draw = Value::from(shared.tb_rule50);
        let win = TB_WIN - ply as Value;
        Some(if wdl < -draw {
            (-win, Bound::Upper)
        } else if wdl > draw {
            (win, Bound::Lower)
        } else {
            (DRAW + 2 * wdl * draw, Bound::Exact)
        })
    }

    /// Début commun à tous les nœuds : comptage, arrêt et règles de nulle.
    /// Renvoie le score du nœud s'il est connu sans recherche.
    #[inline]
    fn enter_node(&mut self, board: &Board, ply: usize) -> Option<Value> {
        self.pv.clear(ply);
        self.nodes += 1;
        self.seldepth = self.seldepth.max(ply);
        if self.should_stop() {
            // La valeur n'a pas d'importance : elle ne sera pas utilisée.
            return Some(DRAW);
        }
        // À la racine, on cherche un coup même si la position est déjà nulle.
        if ply > 0 {
            if board.is_repetition() {
                return Some(DRAW);
            }
            if board.halfmove_clock() >= 100 {
                // Un mat au 100e demi-coup reste un mat.
                let mated = board.in_check() && board.legal_moves().is_empty();
                return Some(if mated { mated_in(ply) } else { DRAW });
            }
        }
        None
    }

    /// Négamax alpha-bêta « fail-soft » : le score renvoyé peut sortir de la
    /// fenêtre `[alpha, beta]`. S'il est `<= alpha`, c'est une borne
    /// supérieure du vrai score ; s'il est `>= beta`, une borne inférieure ;
    /// entre les deux, c'est le score exact.
    ///
    /// Un nœud dont la fenêtre est plus large que la fenêtre nulle est sur la
    /// variante principale (« nœud PV ») : son score exact compte, il n'est
    /// ni élagué par le coup nul ni coupé par un score exact de la table.
    fn negamax(
        &mut self,
        board: &mut Board,
        mut depth: u32,
        ply: usize,
        mut alpha: Value,
        beta: Value,
    ) -> Value {
        if depth == 0 {
            return self.quiescence(board, ply, alpha, beta);
        }
        if let Some(score) = self.enter_node(board, ply) {
            return score;
        }
        let pv_node = beta - alpha > 1;
        let original_alpha = alpha;
        // Recherche sans le coup de la table, qui teste s'il est singulier :
        // la table et les tables de finales parlent de la position avec tous
        // ses coups, elles ne peuvent ni couper ni recevoir le résultat.
        let excluded = self.excluded[ply];

        // Table de transposition : le coup connu sera essayé en premier, et
        // un score assez profond peut couper la recherche. Un score exact à
        // l'intérieur de la fenêtre ne coupe pas : le nœud est alors sur la
        // variante principale, qu'on veut reconstituer en entier.
        let hash = board.hash();
        let tt_hit = self.tt.probe(hash, ply);
        let tt_move = tt_hit.and_then(|hit| hit.mv);
        if let Some(hit) = tt_hit {
            if ply > 0 && excluded.is_none() && hit.depth >= depth {
                let cutoff = match hit.bound {
                    Bound::Exact => hit.score <= alpha || hit.score >= beta,
                    Bound::Lower => hit.score >= beta,
                    Bound::Upper => hit.score <= alpha,
                };
                if cutoff {
                    return hit.score;
                }
            }
        }

        // Tables de finales : le résultat d'une position assez simple. Une
        // nulle coupe toujours, un gain ou une perte s'il sort de la fenêtre ;
        // sinon, sur la variante principale, il borne le score du nœud : un
        // gain ne peut valoir moins, une perte plus.
        let mut tb_floor = -INFINITY;
        let mut tb_ceiling = INFINITY;
        let tablebases = if excluded.is_none() {
            self.probe_tablebases(board, depth, ply)
        } else {
            None
        };
        if let Some((score, bound)) = tablebases {
            let cutoff = match bound {
                Bound::Exact => true,
                Bound::Lower => score >= beta,
                Bound::Upper => score <= alpha,
            };
            if cutoff {
                let depth = (depth + TB_DEPTH_BONUS).min(MAX_DEPTH);
                self.tt.store(hash, None, score, depth, bound, ply);
                return score;
            }
            if pv_node {
                if bound == Bound::Lower {
                    tb_floor = score;
                    alpha = alpha.max(score);
                } else {
                    tb_ceiling = score;
                }
            }
        }

        // Les coups sont générés avant de tester l'horizon : une position sans
        // coup légal est un mat ou un pat, quelle que soit la profondeur.
        let mut moves = if ply == 0 {
            let mut moves = MoveList::new();
            for &mv in self.shared.root_moves.iter() {
                if !self.root_excluded.contains(&mv) {
                    moves.push(mv);
                }
            }
            moves
        } else {
            board.legal_moves()
        };
        if moves.is_empty() {
            return if board.in_check() {
                mated_in(ply)
            } else {
                DRAW
            };
        }
        if let Some(excluded) = excluded {
            let mut others = MoveList::new();
            for &mv in moves.iter().filter(|&&mv| mv != excluded) {
                others.push(mv);
            }
            // Seul coup légal : il est singulier.
            if others.is_empty() {
                return alpha;
            }
            moves = others;
        }
        if ply >= MAX_PLY - 1 {
            return self.evaluate(board);
        }

        let in_check = board.in_check();

        // Nœud que la table ne connaît pas : sans coup à essayer d'abord, sa
        // recherche serait chère et mal ordonnée. Elle se fait un demi-coup
        // moins profond ; l'itération suivante, qui trouvera un coup dans la
        // table, ira plus loin.
        if self.extensions
            && ply > 0
            && excluded.is_none()
            && depth >= IIR_MIN_DEPTH
            && tt_move.is_none()
        {
            depth -= 1;
        }

        // Évaluation statique, sauf en échec : le camp au trait doit d'abord
        // parer, sa position ne se juge pas en l'état. Un score de la table
        // qui la borne du bon côté l'affine : c'est le résultat d'une
        // recherche.
        let static_eval = if in_check {
            NO_EVAL
        } else {
            self.evaluate(board)
        };
        let eval = match tt_hit {
            Some(hit)
                if !in_check
                    && !is_decisive(hit.score)
                    && match hit.bound {
                        Bound::Exact => true,
                        Bound::Lower => hit.score > static_eval,
                        Bound::Upper => hit.score < static_eval,
                    } =>
            {
                hit.score
            }
            _ => static_eval,
        };
        self.evals[ply] = static_eval;
        // L'évaluation progresse depuis le dernier coup du même camp : une
        // position trop belle est coupée plus volontiers, et les coups
        // tranquilles tardifs sont élagués moins tôt.
        let improving = !in_check
            && ply >= 2
            && self.evals[ply - 2] != NO_EVAL
            && static_eval > self.evals[ply - 2];

        // Élagage des positions trop belles : près de l'horizon, une
        // évaluation qui dépasse bêta d'une marge proportionnelle à la
        // profondeur restante coupe le nœud sans recherche. L'adversaire a
        // peu de chances de renverser un tel écart en si peu de coups.
        if self.forward_pruning
            && !pv_node
            && !in_check
            && excluded.is_none()
            && depth <= RFP_MAX_DEPTH
            && !is_decisive(beta)
            && eval - RFP_MARGIN * (depth - u32::from(improving)) as Value >= beta
        {
            return (eval + beta) / 2;
        }

        // Élagage par coup nul : si, même en passant son tour, le camp au
        // trait garde au moins bêta (recherche réduite), un vrai coup ferait
        // a priori encore mieux, et la position est coupée. Le raisonnement
        // tombe en zugzwang, quand passer serait le meilleur « coup » : d'où
        // l'exclusion des finales de pions, où le zugzwang est courant. En
        // échec, passer est illégal ; deux coups nuls de suite ne
        // prouveraient rien.
        if self.null_move_pruning
            && !pv_node
            && !in_check
            && depth >= NULL_MOVE_MIN_DEPTH
            && board.last_move() != Some(Move::NULL)
            && excluded.is_none()
            && board.has_non_pawn_material(board.side_to_move())
            && !is_decisive(beta)
            && eval >= beta
        {
            let reduced = depth.saturating_sub(null_move_reduction(depth, eval - beta));
            self.played[ply] = None;
            self.make_null_move(board);
            let score = -self.negamax(board, reduced, ply + 1, -beta, -beta + 1);
            self.unmake_null_move(board);
            if self.stopped {
                return DRAW;
            }
            if score >= beta {
                // Un mat (ou un gain des tables) vu après un coup nul n'est
                // pas prouvé (le coup nul n'est pas un vrai coup) : on s'en
                // tient à bêta.
                return if is_decisive(score) { beta } else { score };
            }
        }

        // Extension singulière : si le coup de la table, connu pour un score
        // au moins égal à s, est le seul à l'atteindre (une recherche moins
        // profonde sans lui reste sous s moins une marge), c'est un coup
        // forcé, cherché un demi-coup plus loin ; deux, hors de la variante
        // principale, si les autres coups restent loin sous s. Si au contraire
        // un autre coup dépasse bêta même avec cette marge, le nœud est
        // coupé : deux coups au moins réfutent la ligne (« multi-cut »). Si
        // le coup de la table n'est pas singulier mais que son score dépasse
        // bêta, il est cherché un demi-coup moins loin : d'autres coups
        // devraient couper aussi.
        let mut singular_extension = 0;
        if let (Some(tt_move), Some(hit)) = (tt_move, tt_hit) {
            if self.extensions
                && ply > 0
                && excluded.is_none()
                && depth >= SINGULAR_MIN_DEPTH
                && hit.depth + 3 >= depth
                && hit.bound != Bound::Upper
                && !is_decisive(hit.score)
                && moves.contains(&tt_move)
            {
                let singular_beta = hit.score - SINGULAR_MARGIN * depth as Value;
                self.excluded[ply] = Some(tt_move);
                let score = self.negamax(
                    board,
                    (depth - 1) / 2,
                    ply,
                    singular_beta - 1,
                    singular_beta,
                );
                self.excluded[ply] = None;
                if self.stopped {
                    return DRAW;
                }
                self.pv.clear(ply);
                if score < singular_beta {
                    singular_extension = if !pv_node
                        && score < singular_beta - DOUBLE_EXTENSION_MARGIN
                        && self.double_extensions < MAX_DOUBLE_EXTENSIONS
                    {
                        2
                    } else {
                        1
                    };
                } else if singular_beta >= beta {
                    return singular_beta;
                } else if hit.score >= beta {
                    singular_extension = -1;
                }
            }
        }

        // À la racine, le meilleur coup de l'itération précédente d'abord.
        let first = if ply == 0 {
            self.root_best.or(tt_move)
        } else {
            tt_move
        };
        let killers = self.killers.get(ply);
        let picker = MovePicker::new(board, &moves, first, killers, &self.history_view(ply));
        let mut best = -INFINITY;
        let mut best_move = None;
        // Coups tranquilles déjà cherchés sans provoquer de coupure.
        let mut quiets_tried = MoveList::new();
        // Coups cherchés, et coups tranquilles rencontrés (cherchés ou non).
        let mut searched = 0;
        let mut quiets_seen = 0;
        // Les coups ne sont élagués qu'hors de la variante principale, hors
        // échec, et une fois qu'un coup cherché a montré une issue au mat. Un
        // coup qui donne échec est toujours cherché.
        let prune_moves = self.forward_pruning && !pv_node && !in_check;
        for mv in picker {
            let quiet = !is_tactical(mv);
            if quiet {
                quiets_seen += 1;
            }
            let gives_check = board.gives_check(mv);
            if prune_moves && !gives_check && best > -TB_WIN_BOUND {
                // Passé un certain nombre de coups tranquilles, les suivants,
                // que le tri juge les moins prometteurs, ne sont plus cherchés.
                if quiet
                    && depth <= LMP_MAX_DEPTH
                    && quiets_seen > late_move_pruning_threshold(depth, improving)
                {
                    continue;
                }
                // Un coup tranquille change peu l'évaluation : si, même
                // augmentée d'une marge, elle reste sous alpha, il n'est pas
                // cherché.
                if quiet
                    && depth <= FUTILITY_MAX_DEPTH
                    && eval + FUTILITY_BASE + FUTILITY_MARGIN * depth as Value <= alpha
                {
                    continue;
                }
                // Un coup qui perd trop de matériel n'est pas cherché.
                let tolerated = if quiet {
                    SEE_QUIET_MARGIN * depth as Value
                } else {
                    SEE_TACTICAL_MARGIN * (depth * depth) as Value
                };
                if depth <= SEE_PRUNING_MAX_DEPTH && !see_ge(board, mv, -tolerated) {
                    continue;
                }
            }
            // Un coup tranquille tardif est d'abord cherché moins profondément,
            // sauf s'il donne échec, pare un échec ou est un killer ; d'autant
            // moins profondément que l'historique le juge mauvais.
            let reduction = if self.late_move_reductions
                && quiet
                && depth >= LMR_MIN_DEPTH
                && searched >= LMR_MIN_MOVES
                && !in_check
                && !killers.contains(&mv)
                && !gives_check
            {
                let history = self.history_view(ply).quiet_score(board, mv);
                let reduction = late_move_reduction(depth, searched + 1, pv_node) as i32
                    - (history / LMR_HISTORY_STEP).clamp(-2, 2);
                reduction.clamp(0, depth as i32 - 2) as u32
            } else {
                0
            };
            // Un coup qui donne échec est cherché un demi-coup plus loin :
            // la réponse est forcée, et la menace doit être tirée au clair.
            // Le coup de la table reçoit en plus son extension singulière.
            // Pas d'extension au-delà du double de la profondeur de
            // l'itération, pour que les suites d'échecs ne prolongent pas la
            // recherche sans fin.
            let mut extension = if !self.extensions {
                0
            } else if tt_move == Some(mv) && singular_extension > 0 {
                singular_extension
            } else if tt_move == Some(mv) {
                singular_extension + i32::from(gives_check)
            } else {
                i32::from(gives_check)
            };
            if extension > 0 && ply >= 2 * self.root_depth as usize {
                extension = 0;
            }
            let new_depth = (depth as i32 - 1 + extension).max(0) as u32;
            let double = extension == 2;
            self.double_extensions += u32::from(double);
            self.played[ply] = Some(PieceTo::of(board, mv));
            self.make_move(board, mv);
            let score = if searched == 0 {
                // Premier coup, a priori le meilleur : fenêtre complète.
                -self.negamax(board, new_depth, ply + 1, -beta, -alpha)
            } else {
                // Coups suivants : une fenêtre nulle suffit à vérifier qu'ils
                // ne font pas mieux qu'alpha. Après un ordre d'arrêt, le score
                // n'a plus de sens : aucune nouvelle recherche, qui compterait
                // des nœuds en trop.
                let mut score = -self.negamax(
                    board,
                    new_depth.saturating_sub(reduction),
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                );
                if !self.stopped && score > alpha && reduction > 0 {
                    // Mieux qu'attendu : on vérifie à pleine profondeur.
                    score = -self.negamax(board, new_depth, ply + 1, -alpha - 1, -alpha);
                }
                if !self.stopped && score > alpha && score < beta {
                    // Nouveau meilleur coup d'un nœud PV : son score exact.
                    score = -self.negamax(board, new_depth, ply + 1, -beta, -alpha);
                }
                score
            };
            searched += 1;
            self.unmake_move(board, mv);
            self.double_extensions -= u32::from(double);
            if self.stopped {
                return DRAW;
            }

            if score > best {
                best = score;
                if score > alpha {
                    alpha = score;
                    best_move = Some(mv);
                    self.pv.update(ply, mv);
                    if ply == 0 {
                        self.root_score = score;
                    }
                    if alpha >= beta {
                        // Coupure bêta : l'adversaire ne laissera pas jouer
                        // cette ligne, inutile d'examiner les autres coups.
                        // Un coup tranquille qui coupe est retenu pour le tri.
                        if quiet {
                            self.killers.store(ply, mv);
                            let us = board.side_to_move();
                            self.history.update(us, mv, &quiets_tried, depth);
                            let best = PieceTo::of(board, mv);
                            for previous in self.previous_moves(ply).into_iter().flatten() {
                                let tried = quiets_tried.iter().map(|&mv| PieceTo::of(board, mv));
                                self.continuation.update(previous, best, tried, depth);
                            }
                        }
                        break;
                    }
                }
            }
            if quiet {
                quiets_tried.push(mv);
            }
        }

        let best = best.max(tb_floor).min(tb_ceiling);
        let bound = if best >= beta {
            Bound::Lower
        } else if best > original_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        if excluded.is_none() {
            self.tt.store(hash, best_move, best, depth, bound, ply);
        }
        best
    }

    /// Recherche de quiescence : seulement les prises et les promotions en
    /// dame, jusqu'à une position calme. Hors échec, le camp au trait peut
    /// aussi ne rien prendre et garder l'évaluation statique (« stand pat »).
    /// En échec, il doit parer : tous les coups sont examinés.
    fn quiescence(
        &mut self,
        board: &mut Board,
        ply: usize,
        mut alpha: Value,
        beta: Value,
    ) -> Value {
        if let Some(score) = self.enter_node(board, ply) {
            return score;
        }
        // Hors de la variante principale, un score de la table qui suffit à
        // trancher coupe la recherche, quelle que soit sa profondeur.
        if beta - alpha == 1 {
            if let Some(hit) = self.tt.probe(board.hash(), ply) {
                let cutoff = match hit.bound {
                    Bound::Exact => true,
                    Bound::Lower => hit.score >= beta,
                    Bound::Upper => hit.score <= alpha,
                };
                if cutoff {
                    return hit.score;
                }
            }
        }
        // Hors échec, seuls les coups tactiques sont examinés : on ne génère
        // qu'eux, et, s'il n'y a rien à prendre, on vérifie à part qu'il reste
        // un coup (sinon, c'est pat).
        let in_check = board.in_check();
        let mut moves = MoveList::new();
        if in_check {
            generate_legal_moves(board, &mut moves);
            if moves.is_empty() {
                return mated_in(ply);
            }
        } else {
            generate_tactical_moves(board, &mut moves);
            if moves.is_empty() && !has_legal_moves(board) {
                return DRAW;
            }
        }
        if ply >= MAX_PLY - 1 {
            return self.evaluate(board);
        }

        let mut best = -INFINITY;
        let mut stand_pat = NO_EVAL;
        let picker = if in_check {
            let history = HistoryView {
                history: &self.history,
                continuation: &self.continuation,
                previous: [None; 2],
            };
            MovePicker::new(board, &moves, None, NO_KILLERS, &history)
        } else {
            stand_pat = self.evaluate(board);
            if stand_pat >= beta {
                return stand_pat;
            }
            alpha = alpha.max(stand_pat);
            best = stand_pat;
            MovePicker::tactical(board, &moves)
        };

        // Hors échec, une prise n'est pas cherchée si elle ne peut pas
        // ramener le score jusqu'à alpha, même en gagnant la pièce prise sans
        // contrepartie, ou si elle perd du matériel une fois les échanges
        // joués.
        let prune_moves = self.forward_pruning && !in_check;
        for mv in picker {
            if prune_moves {
                if mv.promotion().is_none()
                    && stand_pat + captured_value(board, mv) + DELTA_MARGIN <= alpha
                {
                    continue;
                }
                if !see_ge(board, mv, 0) {
                    continue;
                }
            }
            self.make_move(board, mv);
            let score = -self.quiescence(board, ply + 1, -beta, -alpha);
            self.unmake_move(board, mv);
            if self.stopped {
                return DRAW;
            }

            if score > best {
                best = score;
                if score > alpha {
                    alpha = score;
                    self.pv.update(ply, mv);
                    if alpha >= beta {
                        break;
                    }
                }
            }
        }
        best
    }
}

impl Default for Searcher {
    fn default() -> Searcher {
        Searcher::new()
    }
}
