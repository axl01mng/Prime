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
//! - **Tri des coups** ([`ordering`]) : coup de la table, puis prises par
//!   MVV-LVA, puis coups killers, puis coups tranquilles selon l'historique.
//! - **Table de transposition** ([`tt`]) : coupe les positions déjà cherchées
//!   assez profondément.
//! - **Recherche à fenêtre nulle** (PVS) : le premier coup de chaque nœud est
//!   cherché avec la fenêtre `[alpha, beta]`, les suivants avec la fenêtre
//!   nulle `[alpha, alpha + 1]`, qui répond seulement « mieux qu'alpha ou
//!   non » à moindre coût. Un coup qui fait mieux est cherché de nouveau,
//!   avec la fenêtre complète. Le résultat reste exact.
//! - **Réduction des coups tardifs** (LMR) : grâce au tri, un coup tranquille
//!   essayé tard a peu de chances d'être le meilleur. Il est d'abord cherché
//!   moins profondément ; s'il surprend en faisant mieux qu'alpha, il est
//!   cherché de nouveau à pleine profondeur.
//! - **Élagage par coup nul** : si le camp au trait, même en passant son tour,
//!   garde un score d'au moins bêta (recherche réduite), la position est
//!   coupée sans examiner ses coups.
//! - **Recherche de quiescence** : à l'horizon, au lieu d'évaluer une position
//!   en plein échange, la recherche continue avec les seules prises (et
//!   promotions en dame) jusqu'à une position calme. Le camp au trait peut
//!   toujours refuser de prendre (« stand pat ») : l'évaluation statique est
//!   une borne inférieure de son score.
//!
//! La réduction des coups tardifs et l'élagage par coup nul sont des paris :
//! ils peuvent manquer un coup que la recherche complète aurait vu, en échange
//! d'un arbre bien plus petit, donc d'une recherche plus profonde dans le même
//! temps.
//!
//! [`Searcher::search`] cherche jusqu'à une profondeur donnée (ligne de
//! commande, tests, banc d'essai) ; [`Searcher::think`] cherche sous des
//! limites de profondeur, de nœuds ou de temps, et s'arrête sur ordre (UCI).
//!
//! # Scores
//!
//! Un score est toujours exprimé du point de vue du camp au trait, en
//! centipions. Un mat se note relativement à la racine : `MATE - n` quand le
//! camp au trait mate en `n` demi-coups, `-MATE + n` quand il est maté en `n`
//! demi-coups. Le moteur préfère ainsi le mat le plus rapide, et retarde le
//! plus possible un mat qu'il subit.
//!
//! # Nulles
//!
//! Une position déjà rencontrée (dans la partie ou dans l'arbre) vaut nulle dès
//! sa première répétition : si elle se répète une fois, elle peut se répéter
//! encore. La règle des 50 coups vaut nulle aussi, sauf si le coup qui
//! l'atteint donne mat.

pub mod ordering;
pub mod tt;

#[cfg(test)]
mod tests;

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::board::Board;
use crate::eval::{evaluate, Value};
use crate::moves::{Move, MoveList};
use ordering::{is_tactical, History, Killers, MovePicker, NO_KILLERS};
use tt::{Bound, TranspositionTable, DEFAULT_HASH_MB};

/// Profondeur maximale de l'arbre, en demi-coups depuis la racine
/// (quiescence comprise).
pub const MAX_PLY: usize = 128;

/// Profondeur de recherche maximale acceptée par [`Searcher::search`].
pub const MAX_DEPTH: u32 = MAX_PLY as u32 - 1;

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

/// Score au format UCI : `cp <centipions>`, ou `mate <coups>` pour un mat
/// (coups entiers, négatif quand le camp au trait est maté).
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
    /// toutes profondeurs confondues.
    pub nodes: u64,
    /// Temps écoulé depuis le début de la recherche.
    pub elapsed: Duration,
    /// Remplissage de la table de transposition, en pour mille.
    pub hashfull: u32,
    /// Variante principale : la suite de coups attendue des deux camps.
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
    /// omis s'il n'y a aucun coup (mat ou pat).
    pub fn uci_info(&self) -> String {
        let mut line = format!(
            "info depth {} seldepth {} score {} nodes {} nps {} hashfull {} time {}",
            self.depth,
            self.seldepth,
            UciScore(self.score),
            self.nodes,
            self.nps(),
            self.hashfull,
            self.elapsed.as_millis()
        );
        if !self.pv.is_empty() {
            line.push_str(" pv");
            for mv in &self.pv {
                // L'écriture dans une `String` n'échoue jamais.
                let _ = write!(line, " {mv}");
            }
        }
        line
    }
}

/// Limites d'une recherche lancée par [`Searcher::think`]. Sans aucune limite,
/// la recherche ne s'arrête que sur ordre (voir [`Searcher::stop_flag`]), sur
/// un mat ou à la profondeur [`MAX_DEPTH`].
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
    /// Coups à examiner à la racine ; vide (ou sans aucun coup légal) : tous.
    pub search_moves: Vec<Move>,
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

/// Réduction de l'élagage par coup nul : 2 demi-coups, 3 au-delà de la
/// profondeur 6 (« coup nul adaptatif »).
fn null_move_reduction(depth: u32) -> u32 {
    if depth > 6 {
        3
    } else {
        2
    }
}

/// Moteur de recherche. Il conserve sa table de transposition d'une recherche
/// à l'autre ; les coups killers et l'historique repartent de zéro à chaque
/// recherche.
pub struct Searcher {
    tt: TranspositionTable,
    pv: Box<PvTable>,
    killers: Killers,
    history: History,
    /// Élagage par coup nul et réduction des coups tardifs : ils ne
    /// garantissent pas le score exact. Les tests les désactivent pour
    /// comparer la recherche à un minimax.
    null_move_pruning: bool,
    late_move_reductions: bool,
    nodes: u64,
    seldepth: usize,
    /// Coups examinés à la racine.
    root_moves: MoveList,
    /// Meilleur coup de l'itération précédente, essayé en premier.
    root_best: Option<Move>,
    /// Score du meilleur coup de la racine déjà entièrement cherché.
    root_score: Value,
    /// Ordre d'arrêt, partagé avec le fil qui lit les commandes UCI.
    stop: Arc<AtomicBool>,
    /// Vrai dès que la recherche en cours doit s'interrompre.
    stopped: bool,
    /// Faux tant que la recherche ne doit pas être interrompue.
    interruptible: bool,
    node_limit: u64,
    deadline: Option<Instant>,
}

impl Searcher {
    /// Moteur de recherche avec une table de transposition de
    /// [`DEFAULT_HASH_MB`] mégaoctets.
    pub fn new() -> Searcher {
        Searcher::with_hash_mb(DEFAULT_HASH_MB)
    }

    /// Moteur de recherche avec une table de transposition de `mb`
    /// mégaoctets (0 : sans table).
    pub fn with_hash_mb(mb: usize) -> Searcher {
        Searcher {
            tt: TranspositionTable::new(mb),
            pv: Box::new(PvTable::new()),
            killers: Killers::new(),
            history: History::new(),
            null_move_pruning: true,
            late_move_reductions: true,
            nodes: 0,
            seldepth: 0,
            root_moves: MoveList::new(),
            root_best: None,
            root_score: -INFINITY,
            stop: Arc::new(AtomicBool::new(false)),
            stopped: false,
            interruptible: false,
            node_limit: u64::MAX,
            deadline: None,
        }
    }

    /// Change la taille de la table de transposition (qui est vidée).
    pub fn resize_hash(&mut self, mb: usize) -> Result<(), String> {
        self.tt.resize(mb)
    }

    /// Taille de la table de transposition, en entrées.
    pub fn hash_entries(&self) -> usize {
        self.tt.len()
    }

    /// Vide la table de transposition (nouvelle partie).
    pub fn clear_hash(&mut self) {
        self.tt.clear();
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
        self.iterate(board, &limits, false, |_| {})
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
        self.iterate(board, limits, true, report)
    }

    /// Approfondissement itératif, commun à [`Searcher::search`] et
    /// [`Searcher::think`].
    fn iterate(
        &mut self,
        board: &mut Board,
        limits: &Limits,
        interruptible: bool,
        mut report: impl FnMut(&SearchResult),
    ) -> SearchResult {
        let start = Instant::now();
        self.prepare(board, limits, start);
        let max_depth = limits.depth.unwrap_or(MAX_DEPTH).clamp(1, MAX_DEPTH);

        let mut best: Option<SearchResult> = None;
        for depth in 1..=max_depth {
            self.interruptible = interruptible && depth > 1;
            let Some(result) = self.search_root(board, depth, start) else {
                break; // interrompue avant d'avoir fini son premier coup
            };
            report(&result);
            let interrupted = self.stopped;
            // Plus rien à chercher : aucun coup, ou un mat établi. Un score de
            // mat est prouvé par une suite de coups forcée : le mat trouvé est
            // sûr, même si les réductions ont pu en cacher un plus court.
            let settled = result.best_move.is_none() || is_mate_score(result.score);
            // Un seul coup légal : inutile de consommer le temps de la pendule.
            let forced = self.root_moves.len() == 1 && limits.soft_time.is_some();
            let out_of_time = limits.soft_time.is_some_and(|soft| start.elapsed() >= soft);
            self.root_best = result.best_move;
            best = Some(result);
            if interrupted || settled || forced || out_of_time {
                break;
            }
        }
        best.expect("la profondeur 1 va toujours à son terme")
    }

    /// Prépare une nouvelle recherche commençant à `start` : compteurs, coups
    /// de la racine et limites.
    fn prepare(&mut self, board: &Board, limits: &Limits, start: Instant) {
        self.nodes = 0;
        self.stopped = false;
        self.root_best = None;
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        self.deadline = limits.hard_time.map(|time| start + time);
        self.tt.new_search();
        self.killers.clear();
        self.history.clear();

        let legal = board.legal_moves();
        self.root_moves.clear();
        for &mv in legal.iter() {
            if limits.search_moves.contains(&mv) {
                self.root_moves.push(mv);
            }
        }
        if self.root_moves.is_empty() {
            self.root_moves = legal;
        }
    }

    /// Recherche de la racine à la profondeur `depth`. Si elle est
    /// interrompue, renvoie le meilleur des coups entièrement cherchés, ou
    /// `None` s'il n'y en a aucun.
    fn search_root(
        &mut self,
        board: &mut Board,
        depth: u32,
        start: Instant,
    ) -> Option<SearchResult> {
        self.seldepth = 0;
        self.root_score = -INFINITY;
        let mut score = self.negamax(board, depth, 0, -INFINITY, INFINITY);
        if self.stopped {
            if self.pv.line(0).is_empty() {
                return None;
            }
            score = self.root_score;
        }
        let pv = self.pv.line(0).to_vec();
        Some(SearchResult {
            best_move: pv.first().copied(),
            score,
            depth,
            seldepth: self.seldepth as u32,
            nodes: self.nodes,
            elapsed: start.elapsed(),
            hashfull: self.tt.hashfull(),
            pv,
        })
    }

    /// Vrai si la recherche doit s'interrompre : ordre d'arrêt, limite de
    /// nœuds ou délai dépassé.
    #[inline]
    fn should_stop(&mut self) -> bool {
        if !self.interruptible || self.stopped {
            return self.stopped;
        }
        self.stopped = self.stop.load(Ordering::Relaxed)
            || self.nodes >= self.node_limit
            || (self.nodes % TIME_CHECK_INTERVAL == 0
                && self
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline));
        self.stopped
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
        depth: u32,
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

        // Table de transposition : le coup connu sera essayé en premier, et
        // un score assez profond peut couper la recherche. Un score exact à
        // l'intérieur de la fenêtre ne coupe pas : le nœud est alors sur la
        // variante principale, qu'on veut reconstituer en entier.
        let hash = board.hash();
        let mut tt_move = None;
        if let Some(hit) = self.tt.probe(hash, ply) {
            tt_move = hit.mv;
            if ply > 0 && hit.depth >= depth {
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

        // Les coups sont générés avant de tester l'horizon : une position sans
        // coup légal est un mat ou un pat, quelle que soit la profondeur.
        let moves = if ply == 0 {
            self.root_moves.clone()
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
        if ply >= MAX_PLY - 1 {
            return evaluate(board);
        }

        let in_check = board.in_check();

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
            && board.has_non_pawn_material(board.side_to_move())
            && !is_mate_score(beta)
            && evaluate(board) >= beta
        {
            let reduced = depth.saturating_sub(1 + null_move_reduction(depth));
            board.make_null_move();
            let score = -self.negamax(board, reduced, ply + 1, -beta, -beta + 1);
            board.unmake_null_move();
            if self.stopped {
                return DRAW;
            }
            if score >= beta {
                // Un mat vu après un coup nul n'est pas prouvé (le coup nul
                // n'est pas un vrai coup) : on s'en tient à bêta.
                return if is_mate_score(score) { beta } else { score };
            }
        }

        // À la racine, le meilleur coup de l'itération précédente d'abord.
        let first = if ply == 0 {
            self.root_best.or(tt_move)
        } else {
            tt_move
        };
        let killers = self.killers.get(ply);
        let picker = MovePicker::new(board, &moves, first, killers, &self.history);
        let original_alpha = alpha;
        let mut best = -INFINITY;
        let mut best_move = None;
        // Coups tranquilles déjà cherchés sans provoquer de coupure.
        let mut quiets_tried = MoveList::new();
        for (index, mv) in picker.enumerate() {
            let quiet = !is_tactical(mv);
            board.make_move(mv);
            let score = if index == 0 {
                // Premier coup, a priori le meilleur : fenêtre complète.
                -self.negamax(board, depth - 1, ply + 1, -beta, -alpha)
            } else {
                // Coups suivants : une fenêtre nulle suffit à vérifier qu'ils
                // ne font pas mieux qu'alpha. Les coups tranquilles tardifs
                // sont d'abord cherchés moins profondément, sauf s'ils
                // donnent échec, parent un échec ou sont des killers.
                let reduction = if self.late_move_reductions
                    && quiet
                    && depth >= LMR_MIN_DEPTH
                    && index >= LMR_MIN_MOVES
                    && !in_check
                    && !killers.contains(&mv)
                    && !board.in_check()
                {
                    late_move_reduction(depth, index + 1, pv_node)
                } else {
                    0
                };
                let mut score =
                    -self.negamax(board, depth - 1 - reduction, ply + 1, -alpha - 1, -alpha);
                if score > alpha && reduction > 0 {
                    // Mieux qu'attendu : on vérifie à pleine profondeur.
                    score = -self.negamax(board, depth - 1, ply + 1, -alpha - 1, -alpha);
                }
                if score > alpha && score < beta {
                    // Nouveau meilleur coup d'un nœud PV : son score exact.
                    score = -self.negamax(board, depth - 1, ply + 1, -beta, -alpha);
                }
                score
            };
            board.unmake_move(mv);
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
                        }
                        break;
                    }
                }
            }
            if quiet {
                quiets_tried.push(mv);
            }
        }

        let bound = if best >= beta {
            Bound::Lower
        } else if best > original_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        self.tt.store(hash, best_move, best, depth, bound, ply);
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
        let moves = board.legal_moves();
        let in_check = board.in_check();
        if moves.is_empty() {
            return if in_check { mated_in(ply) } else { DRAW };
        }
        if ply >= MAX_PLY - 1 {
            return evaluate(board);
        }

        let mut best = -INFINITY;
        let picker = if in_check {
            MovePicker::new(board, &moves, None, NO_KILLERS, &self.history)
        } else {
            let stand_pat = evaluate(board);
            if stand_pat >= beta {
                return stand_pat;
            }
            alpha = alpha.max(stand_pat);
            best = stand_pat;
            MovePicker::tactical(board, &moves)
        };

        for mv in picker {
            board.make_move(mv);
            let score = -self.quiescence(board, ply + 1, -beta, -alpha);
            board.unmake_move(mv);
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
