//! Sécurité du roi. Les deux termes ne valent qu'au milieu de partie (leur
//! valeur de finale est nulle) :
//! - le bouclier de pions devant le roi, sur sa colonne et les deux voisines ;
//! - les attaques des pièces adverses sur la zone du roi (sa case et les cases
//!   voisines). Chaque case attaquée compte selon la pièce qui l'attaque ; le
//!   bonus de l'attaquant croît comme le carré de ce total, dès que deux pièces
//!   au moins participent à l'attaque.

use super::{forward_ranks, Score, Value};
use crate::attacks::king_attacks;
use crate::bitboard::{file_bb, rank_bb, Bitboard};
use crate::board::Board;
use crate::types::{Color, PieceType, Square};

/// Pion du bouclier sur la rangée juste devant le roi.
pub const SHIELD_CLOSE: Score = Score::new(12, 0);
/// Pion du bouclier deux rangées devant le roi.
pub const SHIELD_FAR: Score = Score::new(6, 0);
/// Aucun pion de son camp devant le roi sur la colonne.
pub const SHIELD_MISSING: Score = Score::new(-10, 0);

/// Poids d'une case de la zone du roi attaquée, selon le type de la pièce qui
/// l'attaque (dans l'ordre de [`PieceType::index`]).
const ATTACK_WEIGHTS: [i32; 6] = [0, 2, 2, 3, 5, 0];
/// Plafond du bonus d'attaque.
const MAX_ATTACK: Value = 400;

/// Zone du roi en `king` : sa case et les cases voisines.
#[inline]
pub fn zone(king: Square) -> Bitboard {
    king_attacks(king) | king.bb()
}

/// Attaques d'un camp sur la zone du roi adverse.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct KingAttack {
    /// Nombre de pièces qui attaquent la zone.
    attackers: i32,
    /// Cases attaquées, pondérées par [`ATTACK_WEIGHTS`].
    units: i32,
}

impl KingAttack {
    /// Ajoute une pièce de type `kind` qui attaque les cases `attacked` de la
    /// zone.
    #[inline]
    pub fn add(&mut self, kind: PieceType, attacked: Bitboard) {
        if attacked != 0 {
            self.attackers += 1;
            self.units += ATTACK_WEIGHTS[kind.index()] * attacked.count_ones() as i32;
        }
    }

    /// Bonus de l'attaquant : nul avec une seule pièce, puis le carré des
    /// cases attaquées pondérées, divisé par 4 et plafonné.
    pub fn bonus(&self) -> Score {
        if self.attackers < 2 {
            Score::ZERO
        } else {
            Score::new((self.units * self.units / 4).min(MAX_ATTACK), 0)
        }
    }
}

/// Bouclier de pions du roi de `us`.
pub fn shelter(board: &Board, us: Color) -> Score {
    let king = board.king_square(us);
    let pawns = board.colored_pieces(us, PieceType::Pawn) & forward_ranks(us, king.rank());
    let step = match us {
        Color::White => 1,
        Color::Black => -1,
    };
    let close = rank_mask(king.rank() as i32 + step);
    let far = rank_mask(king.rank() as i32 + 2 * step);

    let mut score = Score::ZERO;
    for file in king.file().saturating_sub(1)..=(king.file() + 1).min(7) {
        let shield = pawns & file_bb(file);
        score += if shield & close != 0 {
            SHIELD_CLOSE
        } else if shield & far != 0 {
            SHIELD_FAR
        } else if shield == 0 {
            SHIELD_MISSING
        } else {
            Score::ZERO
        };
    }
    score
}

/// Rangée `rank`, ou rien si elle sort de l'échiquier.
#[inline]
fn rank_mask(rank: i32) -> Bitboard {
    if (0..8).contains(&rank) {
        rank_bb(rank as u8)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelter_of(fen: &str, color: Color) -> Score {
        shelter(&Board::from_fen(fen).unwrap(), color)
    }

    #[test]
    fn king_zone() {
        assert_eq!(zone(Square::E4).count_ones(), 9);
        assert_eq!(zone(Square::H1).count_ones(), 4);
        assert_ne!(zone(Square::G8) & Square::F7.bb(), 0);
    }

    #[test]
    fn pawn_shield() {
        // Roi g1 derrière f2, g2, h2 : bouclier intact.
        let intact = shelter_of("6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1", Color::White);
        assert_eq!(intact, SHIELD_CLOSE * 3);
        // h3 au lieu de h2 : un pion un peu plus loin.
        let h3 = shelter_of("6k1/5ppp/8/8/8/7P/5PP1/6K1 w - - 0 1", Color::White);
        assert_eq!(h3, SHIELD_CLOSE * 2 + SHIELD_FAR);
        // Plus de pion h : colonne ouverte devant le roi.
        let open = shelter_of("6k1/5ppp/8/8/8/8/5PP1/6K1 w - - 0 1", Color::White);
        assert_eq!(open, SHIELD_CLOSE * 2 + SHIELD_MISSING);
        // h4 : trop loin pour protéger, mais la colonne n'est pas ouverte.
        let h4 = shelter_of("6k1/5ppp/8/8/7P/8/5PP1/6K1 w - - 0 1", Color::White);
        assert_eq!(h4, SHIELD_CLOSE * 2);
        // Roi dans le coin : deux colonnes seulement. Même chose côté noir.
        let corner = shelter_of("7k/6pp/8/8/8/8/6PP/7K w - - 0 1", Color::White);
        assert_eq!(corner, SHIELD_CLOSE * 2);
        let black = shelter_of("6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1", Color::Black);
        assert_eq!(black, SHIELD_CLOSE * 3);
    }

    #[test]
    fn an_attack_needs_two_pieces() {
        let mut attack = KingAttack::default();
        attack.add(PieceType::Queen, Square::F7.bb() | Square::H7.bb());
        assert_eq!(attack.bonus(), Score::ZERO);
        // Une pièce qui n'atteint pas la zone ne compte pas.
        attack.add(PieceType::Rook, 0);
        assert_eq!(attack.bonus(), Score::ZERO);
        attack.add(PieceType::Knight, Square::F7.bb());
        // (2 × 5 + 1 × 2)² / 4
        assert_eq!(attack.bonus(), Score::new(36, 0));
        // Le bonus est plafonné.
        for _ in 0..4 {
            attack.add(PieceType::Queen, zone(Square::G8));
        }
        assert_eq!(attack.bonus(), Score::new(MAX_ATTACK, 0));
    }
}
