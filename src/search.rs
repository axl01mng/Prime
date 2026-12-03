//! Recherche : négamax avec élagage alpha-bêta.
//!
//! En v0.2, la recherche explore l'arbre jusqu'à une profondeur fixe et évalue
//! statiquement chaque feuille ([`evaluate`]). Les coups sont essayés dans
//! l'ordre de la génération : l'ordonnancement, l'approfondissement itératif,
//! la table de transposition et la recherche de quiescence arrivent en v0.4.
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

use std::fmt;

use crate::board::Board;
use crate::eval::{evaluate, Value};
use crate::moves::Move;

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
    /// Nombre de nœuds visités (positions atteintes, feuilles comprises).
    pub nodes: u64,
    /// Variante principale : la suite de coups attendue des deux camps.
    pub pv: Vec<Move>,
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

/// Moteur de recherche. Il conserve ses tables d'une recherche à l'autre.
pub struct Searcher {
    nodes: u64,
    pv: Box<PvTable>,
}

impl Searcher {
    pub fn new() -> Searcher {
        Searcher {
            nodes: 0,
            pv: Box::new(PvTable::new()),
        }
    }

    /// Cherche le meilleur coup de `board` à la profondeur `depth` (ramenée
    /// entre 1 et [`MAX_DEPTH`]). Le plateau est rendu dans son état initial.
    pub fn search(&mut self, board: &mut Board, depth: u32) -> SearchResult {
        let depth = depth.clamp(1, MAX_DEPTH);
        self.nodes = 0;
        let score = self.negamax(board, depth, 0, -INFINITY, INFINITY);
        let pv = self.pv.line(0).to_vec();
        SearchResult {
            best_move: pv.first().copied(),
            score,
            depth,
            nodes: self.nodes,
            pv,
        }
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

        // À la racine, on cherche un coup même si la position est déjà nulle.
        if ply > 0 && board.is_repetition() {
            return DRAW;
        }

        // Les coups sont générés avant de tester la profondeur : une feuille
        // sans coup légal est un mat ou un pat, pas une position à évaluer.
        // Sans cela, un mat donné au dernier demi-coup passerait inaperçu.
        let moves = board.legal_moves();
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
}
