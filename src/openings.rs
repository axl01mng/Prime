//! Positions d'ouverture pour les tournois automatisés.
//!
//! Chaque position part de la position initiale et joue quelques demi-coups
//! au hasard, tirés parmi les coups presque aussi bons que le meilleur selon
//! une recherche courte : les ouvertures restent variées sans être absurdes.
//! La position obtenue n'est gardée que si une recherche plus profonde la juge
//! équilibrée, et si elle n'a pas déjà été tirée.
//!
//! Le tirage ne dépend que de la graine et des réglages : la même graine donne
//! les mêmes positions, avec la même version de Prime (une autre évaluation
//! note les coups autrement).

use std::collections::HashSet;

use crate::board::Board;
use crate::eval::Value;
use crate::moves::Move;
use crate::search::{Limits, Searcher};

/// Réglages de la génération.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningSettings {
    /// Demi-coups joués depuis la position initiale.
    pub plies: u32,
    /// Profondeur de la recherche qui note chaque coup candidat.
    pub move_depth: u32,
    /// Écart maximal, en centipions, entre un coup tiré et le meilleur coup.
    pub move_margin: Value,
    /// Profondeur de la recherche qui juge la position finale.
    pub check_depth: u32,
    /// Score maximal, en valeur absolue, de la position finale.
    pub max_score: Value,
}

impl Default for OpeningSettings {
    fn default() -> OpeningSettings {
        OpeningSettings {
            plies: 8,
            move_depth: 4,
            move_margin: 40,
            check_depth: 10,
            max_score: 50,
        }
    }
}

/// Au-delà de ce nombre de tirages ratés d'affilée, la génération s'arrête :
/// les réglages sont trop stricts, ou toutes les positions possibles ont déjà
/// été tirées.
pub const MAX_FAILED_ATTEMPTS: u32 = 10_000;

/// Suite de positions d'ouverture distinctes, au format EPD (la FEN sans les
/// compteurs de coups). Elle ne s'arrête que si aucune nouvelle position n'est
/// trouvée après [`MAX_FAILED_ATTEMPTS`] tirages.
pub struct Openings {
    settings: OpeningSettings,
    rng: Rng,
    searcher: Searcher,
    seen: HashSet<u64>,
}

impl Openings {
    /// Générateur de graine `seed`.
    pub fn new(seed: u64, settings: OpeningSettings) -> Openings {
        Openings {
            settings,
            rng: Rng::new(seed),
            searcher: Searcher::with_hash_mb(16),
            seen: HashSet::new(),
        }
    }

    /// Tire une position ; `None` si elle est rejetée.
    fn attempt(&mut self) -> Option<String> {
        let mut board = Board::startpos();
        for _ in 0..self.settings.plies {
            let moves = board.legal_moves();
            let mut scored = Vec::with_capacity(moves.len());
            for &mv in moves.iter() {
                scored.push((mv, self.score_move(&mut board, mv)));
            }
            let best = scored.iter().map(|&(_, score)| score).max()?;
            let candidates = near_best(&scored, best - self.settings.move_margin);
            board.make_move(candidates[self.rng.below(candidates.len())]);
        }
        // Une position déjà tirée, même rejetée, n'est pas examinée deux fois.
        if board.in_check() || board.legal_moves().is_empty() || !self.seen.insert(board.hash()) {
            return None;
        }
        let limits = Limits {
            depth: Some(self.settings.check_depth),
            ..Limits::default()
        };
        let score = self.searcher.think(&mut board, &limits, |_| {}).score;
        (score.abs() <= self.settings.max_score).then(|| epd(&board))
    }

    /// Score du coup `mv`, du point de vue du camp au trait, par une recherche
    /// restreinte à ce coup.
    fn score_move(&mut self, board: &mut Board, mv: Move) -> Value {
        let limits = Limits {
            depth: Some(self.settings.move_depth),
            search_moves: vec![mv],
            ..Limits::default()
        };
        self.searcher.think(board, &limits, |_| {}).score
    }
}

impl Iterator for Openings {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        for _ in 0..MAX_FAILED_ATTEMPTS {
            if let Some(position) = self.attempt() {
                return Some(position);
            }
        }
        None
    }
}

/// Coups dont le score atteint au moins `threshold`, dans l'ordre d'origine.
fn near_best(scored: &[(Move, Value)], threshold: Value) -> Vec<Move> {
    scored
        .iter()
        .filter(|&&(_, score)| score >= threshold)
        .map(|&(mv, _)| mv)
        .collect()
}

/// Position au format EPD : les quatre premiers champs de la FEN (placement,
/// trait, roques, prise en passant).
fn epd(board: &Board) -> String {
    board
        .to_fen()
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Générateur pseudo-aléatoire xorshift64, initialisé par splitmix64 pour que
/// deux graines voisines donnent des suites sans rapport.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // L'état de xorshift ne doit jamais être nul.
        Rng(z | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Entier tiré dans `0..n` (`n` > 0).
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Réglages réduits, pour des tests rapides.
    fn quick() -> OpeningSettings {
        OpeningSettings {
            plies: 6,
            move_depth: 2,
            move_margin: 40,
            check_depth: 5,
            max_score: 50,
        }
    }

    #[test]
    fn openings_are_legal_distinct_and_playable() {
        let openings: Vec<String> = Openings::new(7, quick()).take(12).collect();
        assert_eq!(openings.len(), 12);
        let mut hashes = HashSet::new();
        for position in &openings {
            assert_eq!(position.split_whitespace().count(), 4, "{position}");
            let board = Board::from_fen(&format!("{position} 0 1"))
                .unwrap_or_else(|err| panic!("{position} : {err}"));
            assert!(!board.in_check(), "{position}");
            assert!(!board.legal_moves().is_empty(), "{position}");
            // Six demi-coups depuis la position initiale : les blancs au trait.
            assert_eq!(board.side_to_move(), crate::types::Color::White);
            assert!(
                hashes.insert(board.hash()),
                "position en double : {position}"
            );
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_openings() {
        let first: Vec<String> = Openings::new(3, quick()).take(5).collect();
        let again: Vec<String> = Openings::new(3, quick()).take(5).collect();
        let other: Vec<String> = Openings::new(4, quick()).take(5).collect();
        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn only_moves_close_to_the_best_are_drawn() {
        let moves: Vec<Move> = Board::startpos()
            .legal_moves()
            .iter()
            .copied()
            .take(4)
            .collect();
        let scored = [
            (moves[0], 30),
            (moves[1], -15),
            (moves[2], 10),
            (moves[3], -10),
        ];
        assert_eq!(near_best(&scored, 30 - 40), [moves[0], moves[2], moves[3]]);
        assert_eq!(near_best(&scored, 30), [moves[0]]);
    }

    #[test]
    fn epd_keeps_the_first_four_fen_fields() {
        let board = Board::from_fen("4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 40").unwrap();
        assert_eq!(epd(&board), "4k3/8/8/8/3pP3/8/8/4K3 b - e3");
        assert_eq!(
            epd(&Board::startpos()),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -"
        );
    }

    #[test]
    fn random_numbers_cover_their_range() {
        let mut rng = Rng::new(0);
        let mut counts = [0u32; 5];
        for _ in 0..5000 {
            counts[rng.below(5)] += 1;
        }
        for count in counts {
            assert!((800..1200).contains(&count), "{counts:?}");
        }
        // Graines voisines : suites différentes dès le premier tirage.
        assert_ne!(Rng::new(1).next(), Rng::new(2).next());
    }
}
