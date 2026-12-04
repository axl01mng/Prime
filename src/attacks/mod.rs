//! Tables d'attaques précalculées.
//!
//! - Pièces sautantes (cavalier, roi, pion) : tables construites à la
//!   compilation par des `const fn`.
//! - Pièces glissantes (fou, tour, dame) : magic bitboards, construits au
//!   premier usage (voir le sous-module `magic`).
//! - [`between`] et [`line()`] : cases entre deux cases alignées, et ligne
//!   entière passant par elles ; elles servent pour les échecs et les clouages.

mod magic;

use crate::bitboard::{Bitboard, FILE_A, FILE_H};
use crate::types::{Color, Square};

/// Sauts du cavalier, en (colonnes, rangées).
const KNIGHT_DELTAS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

/// Déplacements du roi.
const KING_DELTAS: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Prises d'un pion blanc (vers le haut) et d'un pion noir (vers le bas).
const WHITE_PAWN_DELTAS: [(i8, i8); 2] = [(-1, 1), (1, 1)];
const BLACK_PAWN_DELTAS: [(i8, i8); 2] = [(-1, -1), (1, -1)];

/// Directions de la tour et du fou.
const ROOK_DIRECTIONS: [(i8, i8); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];
const BISHOP_DIRECTIONS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

static KNIGHT_ATTACKS: [Bitboard; 64] = leaper_table(&KNIGHT_DELTAS);
static KING_ATTACKS: [Bitboard; 64] = leaper_table(&KING_DELTAS);
static PAWN_ATTACKS: [[Bitboard; 64]; 2] = [
    leaper_table(&WHITE_PAWN_DELTAS),
    leaper_table(&BLACK_PAWN_DELTAS),
];
static BETWEEN: [[Bitboard; 64]; 64] = between_table();
static LINE: [[Bitboard; 64]; 64] = line_table();

/// Construit les tables des pièces glissantes si ce n'est pas déjà fait.
pub fn init() {
    magic::init();
}

/// Cases attaquées par un cavalier en `sq`.
#[inline]
pub fn knight_attacks(sq: Square) -> Bitboard {
    KNIGHT_ATTACKS[sq.index()]
}

/// Cases attaquées par un roi en `sq`.
#[inline]
pub fn king_attacks(sq: Square) -> Bitboard {
    KING_ATTACKS[sq.index()]
}

/// Cases attaquées par un pion de couleur `color` placé en `sq`.
#[inline]
pub fn pawn_attacks(color: Color, sq: Square) -> Bitboard {
    PAWN_ATTACKS[color.index()][sq.index()]
}

/// Cases attaquées par l'ensemble des pions `pawns` de couleur `color`,
/// calculées d'un coup par décalage du bitboard.
#[inline]
pub fn pawn_attacks_bb(color: Color, pawns: Bitboard) -> Bitboard {
    // Les pions de la colonne a ne prennent pas vers l'ouest, ceux de la
    // colonne h pas vers l'est : sans ce masque, le décalage passerait d'un
    // bord à l'autre de l'échiquier.
    let west = pawns & !FILE_A;
    let east = pawns & !FILE_H;
    match color {
        Color::White => (west << 7) | (east << 9),
        Color::Black => (west >> 9) | (east >> 7),
    }
}

/// Cases attaquées par un fou en `sq`, compte tenu des cases occupées :
/// chaque rayon s'arrête sur la première pièce rencontrée (incluse), quelle
/// que soit sa couleur.
#[inline]
pub fn bishop_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    magic::bishop_attacks(sq, occupied)
}

/// Cases attaquées par une tour en `sq` (mêmes conventions que [`bishop_attacks`]).
#[inline]
pub fn rook_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    magic::rook_attacks(sq, occupied)
}

/// Cases attaquées par une dame en `sq`.
#[inline]
pub fn queen_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    bishop_attacks(sq, occupied) | rook_attacks(sq, occupied)
}

/// Cases strictement comprises entre `a` et `b` si elles sont alignées (même
/// colonne, rangée ou diagonale) ; vide sinon.
#[inline]
pub fn between(a: Square, b: Square) -> Bitboard {
    BETWEEN[a.index()][b.index()]
}

/// Ligne entière, d'un bord à l'autre, passant par `a` et `b` si elles sont
/// alignées ; vide sinon. Sert à restreindre les coups d'une pièce clouée.
#[inline]
pub fn line(a: Square, b: Square) -> Bitboard {
    LINE[a.index()][b.index()]
}

/// Attaques d'une pièce glissante calculées rayon par rayon. C'est lent : cette
/// fonction ne sert qu'à construire les tables magiques et, dans les tests, de
/// référence pour les vérifier.
fn sliding_attacks(sq: Square, occupied: Bitboard, directions: &[(i8, i8)]) -> Bitboard {
    let mut attacks = 0;
    for &(df, dr) in directions {
        let mut file = sq.file() as i8 + df;
        let mut rank = sq.rank() as i8 + dr;
        while on_board(file, rank) {
            let target = 1u64 << (rank * 8 + file);
            attacks |= target;
            if occupied & target != 0 {
                break;
            }
            file += df;
            rank += dr;
        }
    }
    attacks
}

// ---------------------------------------------------------------------------
// Construction des tables à la compilation
// ---------------------------------------------------------------------------

/// Vrai si (colonne, rangée) désigne une case de l'échiquier.
// `RangeInclusive::contains` n'est pas utilisable dans une `const fn`.
#[allow(clippy::manual_range_contains)]
const fn on_board(file: i8, rank: i8) -> bool {
    file >= 0 && file < 8 && rank >= 0 && rank < 8
}

/// Cases atteintes depuis `sq` par les sauts `deltas`, sans sortir de l'échiquier.
const fn leaper_attacks(sq: usize, deltas: &[(i8, i8)]) -> Bitboard {
    let file = (sq % 8) as i8;
    let rank = (sq / 8) as i8;
    let mut attacks = 0;
    let mut i = 0;
    while i < deltas.len() {
        let (df, dr) = deltas[i];
        if on_board(file + df, rank + dr) {
            attacks |= 1u64 << ((rank + dr) * 8 + file + df) as u32;
        }
        i += 1;
    }
    attacks
}

const fn leaper_table(deltas: &[(i8, i8)]) -> [Bitboard; 64] {
    let mut table = [0; 64];
    let mut sq = 0;
    while sq < 64 {
        table[sq] = leaper_attacks(sq, deltas);
        sq += 1;
    }
    table
}

/// Rayon partant de `sq` (exclue) dans la direction (df, dr), jusqu'au bord.
const fn ray(sq: usize, df: i8, dr: i8) -> Bitboard {
    let mut file = (sq % 8) as i8 + df;
    let mut rank = (sq / 8) as i8 + dr;
    let mut bb = 0;
    while on_board(file, rank) {
        bb |= 1u64 << (rank * 8 + file) as u32;
        file += df;
        rank += dr;
    }
    bb
}

/// Pas unitaire (df, dr) pour aller de `a` vers `b`, si elles sont distinctes
/// et alignées.
const fn direction(a: usize, b: usize) -> Option<(i8, i8)> {
    let df = (b % 8) as i8 - (a % 8) as i8;
    let dr = (b / 8) as i8 - (a / 8) as i8;
    if a != b && (df == 0 || dr == 0 || df == dr || df == -dr) {
        Some((df.signum(), dr.signum()))
    } else {
        None
    }
}

const fn between_table() -> [[Bitboard; 64]; 64] {
    let mut table = [[0; 64]; 64];
    let mut a = 0;
    while a < 64 {
        let mut b = 0;
        while b < 64 {
            if let Some((df, dr)) = direction(a, b) {
                // Le rayon issu de `a` vers `b`, privé de `b` et de ce qui le suit.
                table[a][b] = ray(a, df, dr) & !ray(b, df, dr) & !(1u64 << b as u32);
            }
            b += 1;
        }
        a += 1;
    }
    table
}

const fn line_table() -> [[Bitboard; 64]; 64] {
    let mut table = [[0; 64]; 64];
    let mut a = 0;
    while a < 64 {
        let mut b = 0;
        while b < 64 {
            if let Some((df, dr)) = direction(a, b) {
                table[a][b] = ray(a, df, dr) | ray(a, -df, -dr) | (1u64 << a as u32);
            }
            b += 1;
        }
        a += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitboard::{FILE_C, RANK_4};

    fn bb(squares: &[Square]) -> Bitboard {
        squares.iter().fold(0, |acc, sq| acc | sq.bb())
    }

    #[test]
    fn leaper_attacks_on_edges_and_center() {
        assert_eq!(knight_attacks(Square::A1), bb(&[Square::B3, Square::C2]));
        assert_eq!(knight_attacks(Square::E4).count_ones(), 8);
        assert_eq!(knight_attacks(Square::H8), bb(&[Square::G6, Square::F7]));
        assert_eq!(
            king_attacks(Square::H8),
            bb(&[Square::G8, Square::G7, Square::H7])
        );
        assert_eq!(king_attacks(Square::E4).count_ones(), 8);
        assert_eq!(
            pawn_attacks(Color::White, Square::E4),
            bb(&[Square::D5, Square::F5])
        );
        assert_eq!(pawn_attacks(Color::White, Square::H2), bb(&[Square::G3]));
        assert_eq!(pawn_attacks(Color::Black, Square::A5), bb(&[Square::B4]));
        assert_eq!(
            pawn_attacks(Color::Black, Square::E4),
            bb(&[Square::D3, Square::F3])
        );
    }

    #[test]
    fn pawn_set_attacks_match_single_pawn_attacks() {
        // Pions sur toutes les colonnes, bords compris, et sur plusieurs rangées.
        let pawns = bb(&[
            Square::A2,
            Square::B5,
            Square::D4,
            Square::E4,
            Square::G7,
            Square::H3,
        ]);
        for color in Color::ALL {
            let expected =
                crate::bitboard::squares(pawns).fold(0, |acc, sq| acc | pawn_attacks(color, sq));
            assert_eq!(pawn_attacks_bb(color, pawns), expected, "{color:?}");
        }
        assert_eq!(pawn_attacks_bb(Color::White, 0), 0);
    }

    #[test]
    fn between_and_line_tables() {
        assert_eq!(
            between(Square::A1, Square::D4),
            bb(&[Square::B2, Square::C3])
        );
        assert_eq!(
            between(Square::D4, Square::A1),
            between(Square::A1, Square::D4)
        );
        assert_eq!(between(Square::E1, Square::E8).count_ones(), 6);
        assert_eq!(between(Square::E1, Square::F2), 0); // cases voisines
        assert_eq!(between(Square::E1, Square::F3), 0); // non alignées
        assert_eq!(between(Square::C3, Square::C3), 0);
        assert_eq!(line(Square::C1, Square::C5), FILE_C);
        assert_eq!(line(Square::H4, Square::B4), RANK_4);
        assert_eq!(
            line(Square::B2, Square::D4),
            bb(&[
                Square::A1,
                Square::B2,
                Square::C3,
                Square::D4,
                Square::E5,
                Square::F6,
                Square::G7,
                Square::H8
            ])
        );
        assert_eq!(line(Square::A1, Square::B3), 0);
    }

    #[test]
    fn magic_attacks_match_ray_scanning() {
        // Occupations pseudo-aléatoires (xorshift64) : les tables magiques
        // doivent donner exactement les attaques calculées rayon par rayon.
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for sq in Square::all() {
            let mut occupancies = vec![0, !0];
            for _ in 0..1000 {
                occupancies.push(next() & next()); // environ 25 % de cases occupées
            }
            for occupied in occupancies {
                assert_eq!(
                    bishop_attacks(sq, occupied),
                    sliding_attacks(sq, occupied, &BISHOP_DIRECTIONS),
                    "fou en {sq}"
                );
                assert_eq!(
                    rook_attacks(sq, occupied),
                    sliding_attacks(sq, occupied, &ROOK_DIRECTIONS),
                    "tour en {sq}"
                );
                assert_eq!(
                    queen_attacks(sq, occupied),
                    bishop_attacks(sq, occupied) | rook_attacks(sq, occupied)
                );
            }
        }
    }
}
