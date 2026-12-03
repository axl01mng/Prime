//! Tests perft.
//!
//! - Positions de référence du Chess Programming Wiki
//!   (<https://www.chessprogramming.org/Perft_Results>), vérifiées à toutes les
//!   profondeurs du tableau (jusqu'à 706 millions de nœuds pour la position 4).
//! - Positions « pièges » de Martin Sedlak (TalkChess) et de Steve Maughan
//!   (<https://www.chessprogramming.net/perfect-perft/>) : prises en passant
//!   illégales, roques donnant échec, promotions, pats et mats.

use prime::board::Board;
use prime::perft::{perft, REFERENCE_POSITIONS};

/// Vérifie perft(d) pour chaque profondeur d connue de la position `name`.
fn check_reference(name: &str) {
    let position = REFERENCE_POSITIONS
        .iter()
        .find(|position| position.name == name)
        .unwrap_or_else(|| panic!("position de référence inconnue : {name}"));
    let mut board = Board::from_fen(position.fen).expect("FEN de référence valide");
    for (depth, &expected) in (1..).zip(position.expected) {
        assert_eq!(
            perft(&mut board, depth),
            expected,
            "{name} : perft({depth}) incorrect"
        );
    }
}

#[test]
fn startpos() {
    check_reference("startpos");
}

#[test]
fn kiwipete() {
    check_reference("kiwipete");
}

#[test]
fn position3() {
    check_reference("position3");
}

#[test]
fn position4() {
    check_reference("position4");
}

#[test]
fn position4_mirrored() {
    check_reference("position4-mirrored");
}

#[test]
fn position5() {
    check_reference("position5");
}

#[test]
fn position6() {
    check_reference("position6");
}

/// Positions pièges : (description, FEN, profondeur, nœuds attendus).
#[rustfmt::skip]
const TRICKY_POSITIONS: &[(&str, &str, u32, u64)] = &[
    ("perte des droits de roque", "1k6/1b6/8/8/7R/8/8/4K2R b K - 0 1", 5, 1_063_513),
    ("prise en passant illégale 1", "3k4/3p4/8/K1P4r/8/8/8/8 b - - 0 1", 6, 1_134_888),
    ("prise en passant illégale 2", "8/8/4k3/8/2p5/8/B2P2K1/8 w - - 0 1", 6, 1_015_133),
    ("prise en passant donnant échec", "8/8/1k6/2b5/2pP4/8/5K2/8 b - d3 0 1", 6, 1_440_467),
    ("petit roque donnant échec", "5k2/8/8/8/8/8/8/4K2R w K - 0 1", 6, 661_072),
    ("grand roque donnant échec", "3k4/8/8/8/8/8/8/R3K3 w Q - 0 1", 6, 803_711),
    ("droits de roque", "r3k2r/1b4bq/8/8/8/8/7B/R3K2R w KQkq - 0 1", 4, 1_274_206),
    ("roque empêché", "r3k2r/8/3Q4/8/8/5q2/8/R3K2R b KQkq - 0 1", 4, 1_720_476),
    ("promotion pour parer l'échec", "2K2r2/4P3/8/8/8/8/8/3k4 w - - 0 1", 6, 3_821_001),
    ("échec à la découverte", "8/8/1P2K3/8/2n5/1q6/8/5k2 b - - 0 1", 5, 1_004_658),
    ("promotion donnant échec", "4k3/1P6/8/8/8/8/K7/8 w - - 0 1", 6, 217_342),
    ("sous-promotion donnant échec", "8/P1k5/K7/8/8/8/8/8 w - - 0 1", 6, 92_683),
    ("autopat", "K1k5/8/P7/8/8/8/8/8 w - - 0 1", 6, 2_217),
    ("pat et mat 1", "8/k1P5/8/1K6/8/8/8/8 w - - 0 1", 7, 567_584),
    ("pat et mat 2", "8/8/2k5/5q2/5n2/8/5K2/8 b - - 0 1", 4, 23_527),
];

#[test]
fn tricky_positions() {
    for &(description, fen, depth, expected) in TRICKY_POSITIONS {
        let mut board = Board::from_fen(fen).unwrap_or_else(|err| panic!("{description} : {err}"));
        assert_eq!(
            perft(&mut board, depth),
            expected,
            "{description} : perft({depth}) incorrect pour {fen}"
        );
    }
}
