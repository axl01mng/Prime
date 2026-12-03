//! Recherche : négamax avec élagage alpha-bêta.
//!
//! La recherche explore l'arbre jusqu'à une profondeur donnée et évalue
//! statiquement chaque feuille ([`evaluate`]). Elle s'utilise de deux façons :
//! - [`Searcher::search`] : une recherche à profondeur fixe, d'un seul tenant
//!   (ligne de commande, tests, banc d'essai) ;
//! - [`Searcher::think`] : la recherche pilotée par le protocole UCI. Elle
//!   cherche à la profondeur 1, puis 2, 3… jusqu'à une limite (profondeur,
//!   nœuds, temps) ou un ordre d'arrêt, et rend le résultat de la dernière
//!   profondeur terminée. Une profondeur interrompue est abandonnée.
//!
//! En v0.3, chaque profondeur repart de zéro et les coups sont essayés dans
//! l'ordre de la génération. L'approfondissement itératif proprement dit (la
//! profondeur précédente sert à trier les coups), la table de transposition et
//! la recherche de quiescence arrivent en v0.4.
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

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::board::Board;
use crate::eval::{evaluate, Value};
use crate::moves::{Move, MoveList};

/// Profondeur maximale de l'arbre, en demi-coups depuis la racine.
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
    /// Nombre de nœuds visités (positions atteintes, feuilles comprises),
    /// toutes profondeurs confondues.
    pub nodes: u64,
    /// Temps écoulé depuis le début de la recherche.
    pub elapsed: Duration,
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
            "info depth {} score {} nodes {} nps {} time {}",
            self.depth,
            UciScore(self.score),
            self.nodes,
            self.nps(),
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

/// Moteur de recherche. Il conserve ses tables d'une recherche à l'autre.
pub struct Searcher {
    nodes: u64,
    pv: Box<PvTable>,
    /// Coups examinés à la racine.
    root_moves: MoveList,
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
    pub fn new() -> Searcher {
        Searcher {
            nodes: 0,
            pv: Box::new(PvTable::new()),
            root_moves: MoveList::new(),
            stop: Arc::new(AtomicBool::new(false)),
            stopped: false,
            interruptible: false,
            node_limit: u64::MAX,
            deadline: None,
        }
    }

    /// Ordre d'arrêt de [`Searcher::think`] : le passer à `true` (depuis un
    /// autre fil) interrompt la recherche, qui rend alors le résultat de la
    /// dernière profondeur terminée. C'est à l'appelant de le remettre à
    /// `false` avant une nouvelle recherche.
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    /// Cherche le meilleur coup de `board` à la profondeur `depth` (ramenée
    /// entre 1 et [`MAX_DEPTH`]), sans limite de temps et sans tenir compte de
    /// l'ordre d'arrêt. Le plateau est rendu dans son état initial.
    pub fn search(&mut self, board: &mut Board, depth: u32) -> SearchResult {
        let start = Instant::now();
        self.prepare(board, &Limits::default(), start);
        self.interruptible = false;
        self.search_root(board, depth.clamp(1, MAX_DEPTH), start)
            .expect("une recherche non interruptible va toujours à son terme")
    }

    /// Recherche pilotée par des limites : profondeurs 1, 2, 3… jusqu'à ce
    /// qu'une limite soit atteinte, que l'ordre d'arrêt soit donné ou qu'un
    /// mat soit établi. `report` reçoit le résultat de chaque profondeur
    /// terminée ; la fonction renvoie le dernier.
    ///
    /// La profondeur 1 va toujours à son terme, quelles que soient les
    /// limites : il y a ainsi toujours un coup à jouer.
    pub fn think(
        &mut self,
        board: &mut Board,
        limits: &Limits,
        mut report: impl FnMut(&SearchResult),
    ) -> SearchResult {
        let start = Instant::now();
        self.prepare(board, limits, start);
        let max_depth = limits.depth.unwrap_or(MAX_DEPTH).clamp(1, MAX_DEPTH);

        let mut best = None;
        for depth in 1..=max_depth {
            self.interruptible = depth > 1;
            let Some(result) = self.search_root(board, depth, start) else {
                break; // profondeur interrompue : son résultat est incomplet
            };
            report(&result);
            // Plus rien à chercher : aucun coup, ou un mat établi (à cette
            // profondeur, tous les mats plus courts auraient été vus).
            let settled = result.best_move.is_none() || is_mate_score(result.score);
            // Un seul coup légal : inutile de consommer le temps de la pendule.
            let forced = self.root_moves.len() == 1 && limits.soft_time.is_some();
            let out_of_time = limits.soft_time.is_some_and(|soft| start.elapsed() >= soft);
            best = Some(result);
            if settled || forced || out_of_time {
                break;
            }
        }
        best.expect("la profondeur 1 va toujours à son terme")
    }

    /// Remet à zéro les compteurs et fixe les coups de la racine et les
    /// limites de la recherche qui commence à `start`.
    fn prepare(&mut self, board: &Board, limits: &Limits, start: Instant) {
        self.nodes = 0;
        self.stopped = false;
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        self.deadline = limits.hard_time.map(|time| start + time);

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

    /// Recherche complète à la profondeur `depth` ; `None` si elle a été
    /// interrompue.
    fn search_root(
        &mut self,
        board: &mut Board,
        depth: u32,
        start: Instant,
    ) -> Option<SearchResult> {
        let score = self.negamax(board, depth, 0, -INFINITY, INFINITY);
        if self.stopped {
            return None;
        }
        let pv = self.pv.line(0).to_vec();
        Some(SearchResult {
            best_move: pv.first().copied(),
            score,
            depth,
            nodes: self.nodes,
            elapsed: start.elapsed(),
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

    /// Négamax alpha-bêta « fail-soft » : le score renvoyé peut sortir de la
    /// fenêtre `[alpha, beta]`. S'il est `<= alpha`, c'est une borne
    /// supérieure du vrai score ; s'il est `>= beta`, une borne inférieure ;
    /// entre les deux, c'est le score exact.
    fn negamax(
        &mut self,
        board: &mut Board,
        depth: u32,
        ply: usize,
        mut alpha: Value,
        beta: Value,
    ) -> Value {
        self.pv.clear(ply);
        self.nodes += 1;
        if self.should_stop() {
            // La valeur n'a pas d'importance : la profondeur sera abandonnée.
            return DRAW;
        }

        // À la racine, on cherche un coup même si la position est déjà nulle.
        if ply > 0 && board.is_repetition() {
            return DRAW;
        }

        // Les coups sont générés avant de tester la profondeur : une feuille
        // sans coup légal est un mat ou un pat, pas une position à évaluer.
        // Sans cela, un mat donné au dernier demi-coup passerait inaperçu.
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
        // Testée après le mat : un mat au 100e demi-coup reste un mat.
        if ply > 0 && board.halfmove_clock() >= 100 {
            return DRAW;
        }
        if depth == 0 || ply >= MAX_PLY - 1 {
            return evaluate(board);
        }

        let mut best = -INFINITY;
        for &mv in moves.iter() {
            board.make_move(mv);
            let score = -self.negamax(board, depth - 1, ply + 1, -beta, -alpha);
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
                        // Coupure bêta : l'adversaire ne laissera pas jouer
                        // cette ligne, inutile d'examiner les autres coups.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perft::REFERENCE_POSITIONS;

    fn board(fen: &str) -> Board {
        Board::from_fen(fen).unwrap_or_else(|err| panic!("{fen} : {err}"))
    }

    fn play(board: &mut Board, moves: &str) {
        for text in moves.split_whitespace() {
            let mv = board
                .parse_uci_move(text)
                .unwrap_or_else(|| panic!("coup illégal : {text}"));
            board.make_move(mv);
        }
    }

    fn search(fen: &str, depth: u32) -> SearchResult {
        Searcher::new().search(&mut board(fen), depth)
    }

    fn best_move(result: &SearchResult) -> String {
        result
            .best_move
            .map(|mv| mv.to_string())
            .unwrap_or_default()
    }

    /// Négamax sans élagage, avec les mêmes règles aux nœuds : la référence à
    /// laquelle comparer l'alpha-bêta.
    fn minimax(board: &mut Board, depth: u32, ply: usize) -> Value {
        if ply > 0 && board.is_repetition() {
            return DRAW;
        }
        let moves = board.legal_moves();
        if moves.is_empty() {
            return if board.in_check() {
                mated_in(ply)
            } else {
                DRAW
            };
        }
        if ply > 0 && board.halfmove_clock() >= 100 {
            return DRAW;
        }
        if depth == 0 {
            return evaluate(board);
        }
        let mut best = -INFINITY;
        for &mv in moves.iter() {
            board.make_move(mv);
            best = best.max(-minimax(board, depth - 1, ply + 1));
            board.unmake_move(mv);
        }
        best
    }

    #[test]
    fn alpha_beta_matches_minimax() {
        for position in REFERENCE_POSITIONS {
            let mut board = board(position.fen);
            for depth in 1..=3 {
                let expected = minimax(&mut board, depth, 0);
                let result = Searcher::new().search(&mut board, depth);
                assert_eq!(
                    result.score, expected,
                    "{} à la profondeur {depth}",
                    position.name
                );
                // Le coup choisi atteint bien ce score.
                let mv = result.best_move.expect("un coup légal existe");
                board.make_move(mv);
                let score = -minimax(&mut board, depth - 1, 1);
                board.unmake_move(mv);
                assert_eq!(score, expected, "{} : {mv}", position.name);
            }
        }
    }

    #[test]
    fn alpha_beta_visits_fewer_nodes() {
        let mut board = board(REFERENCE_POSITIONS[1].fen); // kiwipete
        let nodes = Searcher::new().search(&mut board, 3).nodes;
        // Minimax visiterait 1 + 48 + 2 039 + 97 862 nœuds.
        assert!(nodes < 99_950 / 2, "{nodes} nœuds");
    }

    #[test]
    fn principal_variation_leads_to_the_score() {
        // Sans mat ni nulle dans l'horizon, la variante principale va jusqu'à
        // une feuille dont l'évaluation est le score de la racine (au signe
        // près, selon le camp au trait sur la feuille).
        for (fen, depth) in [
            (REFERENCE_POSITIONS[0].fen, 4),
            (REFERENCE_POSITIONS[1].fen, 3),
            (REFERENCE_POSITIONS[6].fen, 3),
        ] {
            let mut board = board(fen);
            let result = Searcher::new().search(&mut board, depth);
            assert_eq!(result.pv.len(), depth as usize, "{fen}");
            for &mv in &result.pv {
                assert!(board.legal_moves().contains(&mv), "{mv} illégal");
                board.make_move(mv);
            }
            let leaf = evaluate(&board);
            let expected = if depth % 2 == 0 { leaf } else { -leaf };
            assert_eq!(result.score, expected, "{fen}");
        }
    }

    #[test]
    fn search_restores_the_board() {
        for position in REFERENCE_POSITIONS {
            let mut board = board(position.fen);
            let before = board.clone();
            Searcher::new().search(&mut board, 3);
            assert_eq!(board, before, "{}", position.name);
        }
    }

    #[test]
    fn finds_mate_in_one() {
        // Mat du couloir : Ta8#.
        let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1);
        assert_eq!(best_move(&result), "a1a8");
        assert_eq!(result.score, mate_in(1));
        assert_eq!(UciScore(result.score).to_string(), "mate 1");
    }

    #[test]
    fn finds_mate_in_two() {
        // Roi et tour contre roi : Rb6 (seul refuge : Rb8), puis Th8#.
        let result = search("k7/8/2K5/8/8/8/8/7R w - - 0 1", 3);
        assert_eq!(result.score, mate_in(3));
        assert_eq!(UciScore(result.score).to_string(), "mate 2");
        // La variante principale se termine bien par un mat.
        let mut board = board("k7/8/2K5/8/8/8/8/7R w - - 0 1");
        for &mv in &result.pv {
            board.make_move(mv);
        }
        assert!(board.in_check() && board.legal_moves().is_empty());
    }

    #[test]
    fn prefers_the_fastest_mate() {
        // À la profondeur 3, le mat en un reste préféré aux mats en deux.
        let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 3);
        assert_eq!(best_move(&result), "a1a8");
        assert_eq!(result.score, mate_in(1));
    }

    #[test]
    fn sees_its_own_forced_mate() {
        // Seul coup des noirs : Rb8, suivi de Th8#.
        let result = search("k7/8/1K6/8/8/8/8/7R b - - 0 1", 2);
        assert_eq!(best_move(&result), "a8b8");
        assert_eq!(result.score, mated_in(2));
        assert_eq!(UciScore(result.score).to_string(), "mate -1");
    }

    #[test]
    fn mated_and_stalemated_roots() {
        // Le mat le plus rapide (1.f3 e5 2.g4 Dh4#) : les blancs sont matés.
        let mated = search(
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            3,
        );
        assert_eq!(mated.best_move, None);
        assert_eq!(mated.score, mated_in(0));
        assert!(mated.pv.is_empty());
        // Pat : aucun coup, nulle.
        let stalemate = search("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", 3);
        assert_eq!(stalemate.best_move, None);
        assert_eq!(stalemate.score, DRAW);
    }

    #[test]
    fn wins_a_free_queen() {
        let result = search("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1", 2);
        assert_eq!(best_move(&result), "e4d5");
        assert!(result.score > 0);
    }

    #[test]
    fn avoids_stalemating_the_opponent() {
        // Deux façons de prendre la tour : Dxf7 rend les noirs pat, Rxf7
        // garde la dame et gagne.
        let result = search("7k/5r2/6K1/8/8/8/5Q2/8 w - - 0 1", 2);
        assert_ne!(best_move(&result), "f2f7");
        assert!(result.score > 800, "{}", result.score);
    }

    #[test]
    fn the_losing_side_claims_a_repetition() {
        // Les blancs, une dame de moins, peuvent reproduire la position de
        // départ en ramenant leur cavalier en g1.
        let start = "k7/8/8/8/8/8/q7/6NK b - - 0 1";
        let mut board = board(start);
        play(&mut board, "a2b2 g1f3 b2a2");
        let result = Searcher::new().search(&mut board, 2);
        assert_eq!(best_move(&result), "f3g1");
        assert_eq!(result.score, DRAW);

        // Sans cet historique, la même position est perdue.
        let fresh = Searcher::new().search(&mut Board::from_fen(&board.to_fen()).unwrap(), 2);
        assert!(fresh.score < -500, "{}", fresh.score);
    }

    #[test]
    fn fifty_move_rule() {
        // Tout coup des blancs atteint le 100e demi-coup : nulle...
        let drawn = search("7k/8/8/8/8/8/8/1Q5K w - - 99 80", 2);
        assert_eq!(drawn.score, DRAW);
        let winning = search("7k/8/8/8/8/8/8/1Q5K w - - 0 80", 2);
        assert!(winning.score > 800, "{}", winning.score);
        // ... sauf un mat, qui l'emporte sur la règle.
        let mate = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 99 80", 1);
        assert_eq!(mate.score, mate_in(1));
    }

    #[test]
    fn uci_scores() {
        assert_eq!(UciScore(0).to_string(), "cp 0");
        assert_eq!(UciScore(-153).to_string(), "cp -153");
        assert_eq!(UciScore(mate_in(1)).to_string(), "mate 1");
        assert_eq!(UciScore(mate_in(5)).to_string(), "mate 3");
        assert_eq!(UciScore(mated_in(2)).to_string(), "mate -1");
        assert_eq!(UciScore(mated_in(4)).to_string(), "mate -2");
        assert_eq!(UciScore(mated_in(0)).to_string(), "mate 0");
        assert!(is_mate_score(mated_in(0)) && !is_mate_score(MATE_BOUND - 1));
    }

    // --- Recherche pilotée par des limites (`think`) ----------------------

    fn think(fen: &str, limits: &Limits) -> (SearchResult, Vec<SearchResult>) {
        let mut reports = Vec::new();
        let result = Searcher::new().think(&mut board(fen), limits, |r| reports.push(r.clone()));
        (result, reports)
    }

    #[test]
    fn think_reports_every_depth() {
        let limits = Limits {
            depth: Some(4),
            ..Limits::default()
        };
        let (result, reports) = think(REFERENCE_POSITIONS[0].fen, &limits);
        let depths: Vec<u32> = reports.iter().map(|r| r.depth).collect();
        assert_eq!(depths, [1, 2, 3, 4]);
        assert_eq!(&result, reports.last().unwrap());
        // Chaque profondeur donne le même résultat qu'une recherche isolée ;
        // seuls les nœuds s'additionnent.
        let alone = Searcher::new().search(&mut board(REFERENCE_POSITIONS[0].fen), 4);
        assert_eq!((result.score, &result.pv), (alone.score, &alone.pv));
        let total: u64 = (1..=4)
            .map(|depth| Searcher::new().search(&mut Board::startpos(), depth).nodes)
            .sum();
        assert_eq!(result.nodes, total);
    }

    #[test]
    fn think_stops_once_a_mate_is_established() {
        // Sans aucune limite, la recherche s'arrête au mat en deux.
        let (result, reports) = think("k7/8/2K5/8/8/8/8/7R w - - 0 1", &Limits::default());
        assert_eq!(result.depth, 3);
        assert_eq!(result.score, mate_in(3));
        assert_eq!(reports.len(), 3);
        // Aucun coup légal : une seule profondeur.
        let (result, _) = think("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", &Limits::default());
        assert_eq!((result.depth, result.best_move), (1, None));
    }

    #[test]
    fn think_respects_the_node_limit() {
        // Profondeurs 1 à 3 : 849 nœuds ; la profondeur 4 est interrompue.
        let limits = Limits {
            nodes: Some(1_000),
            ..Limits::default()
        };
        let (result, _) = think(REFERENCE_POSITIONS[0].fen, &limits);
        assert_eq!(result.depth, 3);
        assert_eq!(result.nodes, 849);
    }

    #[test]
    fn think_respects_the_time_limits() {
        let limits = Limits {
            soft_time: Some(Duration::from_millis(50)),
            hard_time: Some(Duration::from_millis(100)),
            ..Limits::default()
        };
        let start = Instant::now();
        let (result, _) = think(REFERENCE_POSITIONS[1].fen, &limits);
        assert!(
            start.elapsed() < Duration::from_millis(600),
            "{:?}",
            start.elapsed()
        );
        assert!(result.best_move.is_some());
        // Délai nul : seule la profondeur 1, toujours terminée.
        let limits = Limits {
            soft_time: Some(Duration::ZERO),
            hard_time: Some(Duration::ZERO),
            ..Limits::default()
        };
        let (result, _) = think(REFERENCE_POSITIONS[1].fen, &limits);
        assert_eq!(result.depth, 1);
    }

    #[test]
    fn think_obeys_the_stop_flag() {
        let mut searcher = Searcher::new();
        searcher.stop_flag().store(true, Ordering::SeqCst);
        let result = searcher.think(&mut Board::startpos(), &Limits::default(), |_| {});
        // L'arrêt était demandé d'avance : la profondeur 1 est tout de même
        // terminée, pour avoir un coup à jouer.
        assert_eq!(result.depth, 1);
        assert!(result.best_move.is_some());
        // `search` ignore l'ordre d'arrêt.
        assert_eq!(searcher.search(&mut Board::startpos(), 3).depth, 3);
    }

    #[test]
    fn think_plays_a_forced_move_at_once() {
        // Un seul coup légal (Rb8) et une pendule : pas besoin de chercher.
        let fen = "k7/8/1K6/8/8/8/8/7R b - - 0 1";
        let limits = Limits {
            soft_time: Some(Duration::from_secs(10)),
            hard_time: Some(Duration::from_secs(30)),
            ..Limits::default()
        };
        let (result, _) = think(fen, &limits);
        assert_eq!(
            (result.depth, result.best_move.unwrap().to_string().as_str()),
            (1, "a8b8")
        );
    }

    #[test]
    fn think_restricts_the_root_moves() {
        let mut board = Board::startpos();
        let a3 = board.parse_uci_move("a2a3").unwrap();
        let limits = Limits {
            depth: Some(3),
            search_moves: vec![a3],
            ..Limits::default()
        };
        let result = Searcher::new().think(&mut board, &limits, |_| {});
        assert_eq!(result.best_move, Some(a3));
        // Aucun coup légal dans la liste : tous les coups sont examinés.
        let limits = Limits {
            depth: Some(1),
            search_moves: vec![Move::NULL],
            ..Limits::default()
        };
        let result = Searcher::new().think(&mut board, &limits, |_| {});
        assert_eq!(result.nodes, 21);
    }

    #[test]
    fn uci_info_line() {
        let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1);
        let info = result.uci_info();
        assert!(
            info.starts_with("info depth 1 score mate 1 nodes "),
            "{info}"
        );
        assert!(info.ends_with(" pv a1a8"), "{info}");
        let mated = search(
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            1,
        );
        assert!(!mated.uci_info().contains("pv"));
    }
}
