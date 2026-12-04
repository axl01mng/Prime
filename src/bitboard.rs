//! Bitboards : un `u64` dont le bit `i` représente la case d'index `i`
//! (bit 0 = a1, bit 7 = h1, bit 56 = a8, bit 63 = h8).

use crate::types::Square;

/// Ensemble de cases, un bit par case.
pub type Bitboard = u64;

pub const EMPTY: Bitboard = 0;

pub const FILE_A: Bitboard = 0x0101_0101_0101_0101;
pub const FILE_B: Bitboard = FILE_A << 1;
pub const FILE_C: Bitboard = FILE_A << 2;
pub const FILE_D: Bitboard = FILE_A << 3;
pub const FILE_E: Bitboard = FILE_A << 4;
pub const FILE_F: Bitboard = FILE_A << 5;
pub const FILE_G: Bitboard = FILE_A << 6;
pub const FILE_H: Bitboard = FILE_A << 7;

pub const RANK_1: Bitboard = 0xFF;
pub const RANK_2: Bitboard = RANK_1 << 8;
pub const RANK_3: Bitboard = RANK_1 << 16;
pub const RANK_4: Bitboard = RANK_1 << 24;
pub const RANK_5: Bitboard = RANK_1 << 32;
pub const RANK_6: Bitboard = RANK_1 << 40;
pub const RANK_7: Bitboard = RANK_1 << 48;
pub const RANK_8: Bitboard = RANK_1 << 56;

/// Cases blanches (b1, d1… a2, c2…) ; a1 est une case noire.
pub const LIGHT_SQUARES: Bitboard = 0x55AA_55AA_55AA_55AA;
/// Cases noires.
pub const DARK_SQUARES: Bitboard = !LIGHT_SQUARES;

/// Colonne `file` (0 = colonne a).
#[inline]
pub const fn file_bb(file: u8) -> Bitboard {
    FILE_A << file
}

/// Rangée `rank` (0 = 1ʳᵉ rangée).
#[inline]
pub const fn rank_bb(rank: u8) -> Bitboard {
    RANK_1 << (8 * rank)
}

/// Case du bit de poids faible. `bb` ne doit pas être vide.
#[inline]
pub fn lsb(bb: Bitboard) -> Square {
    debug_assert!(bb != 0);
    Square::new(bb.trailing_zeros() as u8)
}

/// Retire le bit de poids faible de `bb` et renvoie sa case.
#[inline]
pub fn pop_lsb(bb: &mut Bitboard) -> Square {
    let sq = lsb(*bb);
    *bb &= *bb - 1;
    sq
}

/// Vrai si `bb` contient au moins deux cases.
#[inline]
pub const fn more_than_one(bb: Bitboard) -> bool {
    bb & bb.wrapping_sub(1) != 0
}

/// Itère sur les cases de `bb`, de a1 vers h8.
#[inline]
pub fn squares(bb: Bitboard) -> Squares {
    Squares(bb)
}

/// Itérateur renvoyé par [`squares`].
#[derive(Copy, Clone, Debug)]
pub struct Squares(Bitboard);

impl Iterator for Squares {
    type Item = Square;

    #[inline]
    fn next(&mut self) -> Option<Square> {
        if self.0 == 0 {
            None
        } else {
            Some(pop_lsb(&mut self.0))
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.0.count_ones() as usize;
        (n, Some(n))
    }
}

impl ExactSizeIterator for Squares {}

/// Dessin ASCII d'un bitboard (8ᵉ rangée en haut), pour le débogage.
pub fn pretty(bb: Bitboard) -> String {
    let mut out = String::with_capacity(128);
    for rank in (0..8).rev() {
        for file in 0..8 {
            let sq = Square::from_coords(file, rank);
            out.push(if bb & sq.bb() != 0 { 'X' } else { '.' });
            out.push(if file < 7 { ' ' } else { '\n' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_are_iterated_from_a1_to_h8() {
        let bb = Square::H8.bb() | Square::A1.bb() | Square::E4.bb();
        let found: Vec<Square> = squares(bb).collect();
        assert_eq!(found, [Square::A1, Square::E4, Square::H8]);
        assert_eq!(squares(bb).len(), 3);
    }

    #[test]
    fn more_than_one_counts_correctly() {
        assert!(!more_than_one(EMPTY));
        assert!(!more_than_one(Square::D4.bb()));
        assert!(more_than_one(Square::D4.bb() | Square::A1.bb()));
    }

    #[test]
    fn files_and_ranks() {
        assert_eq!(file_bb(0), FILE_A);
        assert_eq!(file_bb(7), FILE_H);
        assert_eq!(rank_bb(0), RANK_1);
        assert_eq!(rank_bb(7), RANK_8);
        assert_eq!(FILE_E & RANK_4, Square::E4.bb());
        assert_eq!(
            FILE_A | FILE_B | FILE_C | FILE_D,
            !(FILE_E | FILE_F | FILE_G | FILE_H)
        );
        assert_eq!(
            RANK_2 | RANK_3 | RANK_5 | RANK_6 | RANK_7,
            !(RANK_1 | RANK_4 | RANK_8)
        );
    }

    #[test]
    fn square_colors() {
        // Une case est blanche quand la somme colonne + rangée est impaire.
        for sq in Square::all() {
            let light = (sq.file() + sq.rank()) % 2 == 1;
            assert_eq!(LIGHT_SQUARES & sq.bb() != 0, light, "{sq}");
            assert_eq!(DARK_SQUARES & sq.bb() != 0, !light, "{sq}");
        }
        assert_ne!(DARK_SQUARES & Square::A1.bb(), 0);
        assert_ne!(LIGHT_SQUARES & Square::H1.bb(), 0);
        assert_eq!(LIGHT_SQUARES.count_ones(), 32);
    }

    #[test]
    fn pretty_prints_rank_8_first() {
        let drawing = pretty(Square::A8.bb() | Square::H1.bb());
        assert!(drawing.starts_with("X . . . . . . .\n"));
        assert!(drawing.ends_with(". . . . . . . X\n"));
    }
}
