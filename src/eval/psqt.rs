//! Tables de position (« piece-square tables »).
//!
//! Les valeurs sont celles de la « Simplified Evaluation Function » de Tomasz
//! Michniewski, publiée sur le Chess Programming Wiki
//! (<https://www.chessprogramming.org/Simplified_Evaluation_Function>).
//! Seul le roi a deux tables : au milieu de partie il doit rester à l'abri
//! derrière ses pions, en finale il doit se centraliser.
//!
//! Les tables sont écrites telles qu'on voit l'échiquier depuis le camp blanc :
//! la première ligne est la 8e rangée, la dernière la 1re. Une pièce blanche
//! sur la case `sq` se lit donc à l'indice `sq ^ 56` (rangée retournée) ; une
//! pièce noire, que l'on regarde depuis son propre camp, se lit à l'indice `sq`.

use super::{Score, Value};
use crate::types::{Color, PieceType, Square};

#[rustfmt::skip]
const PAWN: [Value; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
    50, 50, 50, 50, 50, 50, 50, 50,
    10, 10, 20, 30, 30, 20, 10, 10,
     5,  5, 10, 25, 25, 10,  5,  5,
     0,  0,  0, 20, 20,  0,  0,  0,
     5, -5,-10,  0,  0,-10, -5,  5,
     5, 10, 10,-20,-20, 10, 10,  5,
     0,  0,  0,  0,  0,  0,  0,  0,
];

#[rustfmt::skip]
const KNIGHT: [Value; 64] = [
    -50,-40,-30,-30,-30,-30,-40,-50,
    -40,-20,  0,  0,  0,  0,-20,-40,
    -30,  0, 10, 15, 15, 10,  0,-30,
    -30,  5, 15, 20, 20, 15,  5,-30,
    -30,  0, 15, 20, 20, 15,  0,-30,
    -30,  5, 10, 15, 15, 10,  5,-30,
    -40,-20,  0,  5,  5,  0,-20,-40,
    -50,-40,-30,-30,-30,-30,-40,-50,
];

#[rustfmt::skip]
const BISHOP: [Value; 64] = [
    -20,-10,-10,-10,-10,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5, 10, 10,  5,  0,-10,
    -10,  5,  5, 10, 10,  5,  5,-10,
    -10,  0, 10, 10, 10, 10,  0,-10,
    -10, 10, 10, 10, 10, 10, 10,-10,
    -10,  5,  0,  0,  0,  0,  5,-10,
    -20,-10,-10,-10,-10,-10,-10,-20,
];

#[rustfmt::skip]
const ROOK: [Value; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
     5, 10, 10, 10, 10, 10, 10,  5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
     0,  0,  0,  5,  5,  0,  0,  0,
];

#[rustfmt::skip]
const QUEEN: [Value; 64] = [
    -20,-10,-10, -5, -5,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5,  5,  5,  5,  0,-10,
     -5,  0,  5,  5,  5,  5,  0, -5,
      0,  0,  5,  5,  5,  5,  0, -5,
    -10,  5,  5,  5,  5,  5,  0,-10,
    -10,  0,  5,  0,  0,  0,  0,-10,
    -20,-10,-10, -5, -5,-10,-10,-20,
];

#[rustfmt::skip]
const KING_MIDDLEGAME: [Value; 64] = [
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -20,-30,-30,-40,-40,-30,-30,-20,
    -10,-20,-20,-20,-20,-20,-20,-10,
     20, 20,  0,  0,  0,  0, 20, 20,
     20, 30, 10,  0,  0, 10, 30, 20,
];

#[rustfmt::skip]
const KING_ENDGAME: [Value; 64] = [
    -50,-40,-30,-20,-20,-30,-40,-50,
    -30,-20,-10,  0,  0,-10,-20,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-30,  0,  0,  0,  0,-30,-30,
    -50,-30,-30,-30,-30,-30,-30,-50,
];

/// Tables (milieu de partie, finale) de chaque type de pièce, dans l'ordre de
/// [`PieceType::index`].
const SOURCE: [(&[Value; 64], &[Value; 64]); 6] = [
    (&PAWN, &PAWN),
    (&KNIGHT, &KNIGHT),
    (&BISHOP, &BISHOP),
    (&ROOK, &ROOK),
    (&QUEEN, &QUEEN),
    (&KING_MIDDLEGAME, &KING_ENDGAME),
];

/// Bonus de position indexé par `[couleur][type de pièce][case]`, du point de
/// vue du camp qui possède la pièce. Construit à la compilation.
static TABLE: [[[Score; 64]; 6]; 2] = build_table();

const fn build_table() -> [[[Score; 64]; 6]; 2] {
    let mut table = [[[Score::ZERO; 64]; 6]; 2];
    let mut kind = 0;
    while kind < 6 {
        let (mg, eg) = SOURCE[kind];
        let mut sq = 0;
        while sq < 64 {
            table[Color::White as usize][kind][sq] = Score::new(mg[sq ^ 56], eg[sq ^ 56]);
            table[Color::Black as usize][kind][sq] = Score::new(mg[sq], eg[sq]);
            sq += 1;
        }
        kind += 1;
    }
    table
}

/// Bonus de position d'une pièce de `color` et de type `kind` posée en `sq`,
/// du point de vue de `color`.
#[inline]
pub fn psqt(color: Color, kind: PieceType, sq: Square) -> Score {
    TABLE[color.index()][kind.index()][sq.index()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_tables_are_read_from_rank_one_upwards() {
        // Pion blanc en e2 : -20 (avant-dernière ligne de la table) ; en e7 :
        // +50 (deuxième ligne).
        assert_eq!(psqt(Color::White, PieceType::Pawn, Square::E2).mg, -20);
        assert_eq!(psqt(Color::White, PieceType::Pawn, Square::E7).mg, 50);
        // Roi blanc roqué en g1 : +30 au milieu de partie, -30 en finale.
        assert_eq!(
            psqt(Color::White, PieceType::King, Square::G1),
            Score::new(30, -30)
        );
    }

    #[test]
    fn black_tables_mirror_white_tables() {
        for sq in Square::all() {
            let mirrored = Square::new(sq.index() as u8 ^ 56);
            for kind in PieceType::ALL {
                assert_eq!(
                    psqt(Color::Black, kind, sq),
                    psqt(Color::White, kind, mirrored),
                    "{kind:?} en {sq}"
                );
            }
        }
    }

    #[test]
    fn tables_are_symmetric_left_to_right() {
        // Aucune table ne favorise une aile, sauf celle de la dame (asymétrique
        // sur les 3e et 4e rangées, comme sur la page source) : on le vérifie
        // pour repérer une faute de recopie.
        for kind in PieceType::ALL {
            if kind == PieceType::Queen {
                continue;
            }
            for sq in Square::all() {
                let opposite = Square::new(sq.index() as u8 ^ 7);
                assert_eq!(
                    psqt(Color::White, kind, sq),
                    psqt(Color::White, kind, opposite),
                    "{kind:?} en {sq}"
                );
            }
        }
    }
}
