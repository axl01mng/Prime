//! Perft : nombre de feuilles de l'arbre des coups légaux à une profondeur
//! donnée. C'est le test de référence d'un générateur de coups : les valeurs
//! exactes sont connues pour de nombreuses positions, et la moindre erreur
//! (roque, prise en passant, promotion, clouage…) les fait dévier.

use crate::board::{Board, STARTPOS_FEN};
use crate::movegen::generate_legal_moves;
use crate::moves::{Move, MoveList};

/// Nombre de feuilles à la profondeur `depth`.
///
/// Au dernier niveau, les coups ne sont pas joués : comme ils sont tous
/// légaux, il suffit de les compter (« bulk counting »).
pub fn perft(board: &mut Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut moves = MoveList::new();
    generate_legal_moves(board, &mut moves);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0;
    for &mv in moves.iter() {
        board.make_move(mv);
        nodes += perft(board, depth - 1);
        board.unmake_move(mv);
    }
    nodes
}

/// « Divide » : `perft(depth - 1)` après chacun des coups légaux. En comparant
/// ces sous-totaux à ceux d'un moteur de référence, on isole le coup dont le
/// sous-arbre est faux, puis on recommence depuis la position obtenue.
pub fn divide(board: &mut Board, depth: u32) -> Vec<(Move, u64)> {
    assert!(depth >= 1, "divide demande une profondeur d'au moins 1");
    let moves = board.legal_moves();
    moves
        .iter()
        .map(|&mv| {
            board.make_move(mv);
            let nodes = perft(board, depth - 1);
            board.unmake_move(mv);
            (mv, nodes)
        })
        .collect()
}

/// Position de référence pour perft, avec ses valeurs attendues.
#[derive(Copy, Clone, Debug)]
pub struct PerftPosition {
    pub name: &'static str,
    pub fen: &'static str,
    /// `expected[d - 1]` est la valeur de perft(d), pour d = 1, 2, …
    pub expected: &'static [u64],
    /// Profondeur utilisée par `prime bench`.
    pub bench_depth: u32,
}

/// Positions de référence du Chess Programming Wiki
/// (<https://www.chessprogramming.org/Perft_Results>).
pub const REFERENCE_POSITIONS: &[PerftPosition] = &[
    PerftPosition {
        name: "startpos",
        fen: STARTPOS_FEN,
        expected: &[20, 400, 8_902, 197_281, 4_865_609, 119_060_324],
        bench_depth: 6,
    },
    PerftPosition {
        name: "kiwipete",
        fen: "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        expected: &[48, 2_039, 97_862, 4_085_603, 193_690_690],
        bench_depth: 5,
    },
    PerftPosition {
        name: "position3",
        fen: "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        expected: &[14, 191, 2_812, 43_238, 674_624, 11_030_083, 178_633_661],
        bench_depth: 7,
    },
    PerftPosition {
        name: "position4",
        fen: "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        expected: &[6, 264, 9_467, 422_333, 15_833_292, 706_045_033],
        bench_depth: 5,
    },
    PerftPosition {
        name: "position4-mirrored",
        fen: "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1",
        expected: &[6, 264, 9_467, 422_333, 15_833_292, 706_045_033],
        bench_depth: 5,
    },
    PerftPosition {
        name: "position5",
        fen: "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        expected: &[44, 1_486, 62_379, 2_103_487, 89_941_194],
        bench_depth: 5,
    },
    PerftPosition {
        name: "position6",
        fen: "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        expected: &[46, 2_079, 89_890, 3_894_594, 164_075_551],
        bench_depth: 5,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_table_is_consistent() {
        for position in REFERENCE_POSITIONS {
            let max_depth = position.expected.len() as u32;
            assert!(position.bench_depth >= 1 && position.bench_depth <= max_depth);
            assert!(Board::from_fen(position.fen).is_ok(), "{}", position.name);
        }
    }

    #[test]
    fn divide_sums_to_perft() {
        let mut board = Board::startpos();
        let split = divide(&mut board, 3);
        assert_eq!(split.len(), 20);
        assert_eq!(split.iter().map(|&(_, nodes)| nodes).sum::<u64>(), 8_902);
        assert_eq!(perft(&mut board, 0), 1);
    }
}
