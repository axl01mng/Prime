//! Finales.
//!
//! - Facteur d'échelle : certaines finales sont nulles, ou presque, malgré un
//!   avantage matériel (pièce mineure seule, tour contre fou, fous de couleurs
//!   opposées…). L'évaluation y est multipliée par un facteur compris entre 0
//!   et [`SCALE_NORMAL`], calculé pour le camp qui mène.
//! - « Mop-up » : contre un roi seul, le camp fort n'a pas de pion à pousser
//!   et la recherche ne voit pas assez loin pour trouver le mat. Le bonus le
//!   guide : il récompense le roi adverse repoussé vers le bord (vers un coin
//!   de la couleur du fou, avec fou et cavalier) et son propre roi qui s'en
//!   approche.

use super::{piece_value, Value};
use crate::bitboard::{squares, LIGHT_SQUARES};
use crate::board::Board;
use crate::types::{Color, PieceType, Square};

/// Facteur d'échelle d'une finale ordinaire : l'évaluation est inchangée.
pub const SCALE_NORMAL: i32 = 64;
/// Finale sans pion où le camp fort a trop peu d'avance pour forcer le gain.
const SCALE_HARD_TO_WIN: i32 = 16;
/// Fous de couleurs opposées, sans autre pièce.
const SCALE_OPPOSITE_BISHOPS: i32 = 32;

/// Mop-up : bonus par pas qui sépare le roi seul du centre de l'échiquier.
const MOP_UP_EDGE: Value = 10;
/// Mop-up : bonus par pas de rapprochement des deux rois.
const MOP_UP_KINGS: Value = 4;

/// Valeur des pièces de `color`, pions exclus.
fn non_pawn_material(board: &Board, color: Color) -> Value {
    [
        PieceType::Knight,
        PieceType::Bishop,
        PieceType::Rook,
        PieceType::Queen,
    ]
    .into_iter()
    .map(|kind| piece_value(kind) * board.colored_pieces(color, kind).count_ones() as Value)
    .sum()
}

/// Vrai si `color` n'a plus que son roi.
fn bare_king(board: &Board, color: Color) -> bool {
    board.colors(color) == board.colored_pieces(color, PieceType::King)
}

/// Facteur d'échelle, sur [`SCALE_NORMAL`], pour le camp `strong` qui mène.
pub fn scale_factor(board: &Board, strong: Color) -> i32 {
    let weak = !strong;
    let strong_material = non_pawn_material(board, strong);
    let weak_material = non_pawn_material(board, weak);

    if board.colored_pieces(strong, PieceType::Pawn) == 0 {
        // Sans pion, une avance d'au plus un fou ne suffit pas à gagner (tour
        // contre fou, tour et cavalier contre tour…), et une pièce mineure
        // seule ne peut même pas mater.
        if strong_material - weak_material <= piece_value(PieceType::Bishop) {
            return if strong_material < piece_value(PieceType::Rook) {
                0
            } else {
                SCALE_HARD_TO_WIN
            };
        }
        // Deux cavaliers ne forcent pas le mat d'un roi seul.
        if strong_material == 2 * piece_value(PieceType::Knight)
            && board.colored_pieces(strong, PieceType::Knight).count_ones() == 2
            && bare_king(board, weak)
        {
            return 0;
        }
    }

    // Fous de couleurs opposées, chaque camp n'ayant que son fou et des
    // pions : les pions de plus suffisent rarement à gagner.
    let bishop = piece_value(PieceType::Bishop);
    let strong_bishops = board.colored_pieces(strong, PieceType::Bishop);
    let weak_bishops = board.colored_pieces(weak, PieceType::Bishop);
    if strong_material == bishop
        && weak_material == bishop
        && strong_bishops.count_ones() == 1
        && weak_bishops.count_ones() == 1
        && (strong_bishops & LIGHT_SQUARES == 0) != (weak_bishops & LIGHT_SQUARES == 0)
    {
        return SCALE_OPPOSITE_BISHOPS;
    }
    SCALE_NORMAL
}

/// Vrai si le camp adverse de `strong` n'a plus que son roi et que `strong`
/// peut le mater sans promotion : avec une dame, une tour, deux fous, ou un
/// fou et un cavalier.
pub fn can_mate_bare_king(board: &Board, strong: Color) -> bool {
    if !bare_king(board, !strong) {
        return false;
    }
    let count = |kind| board.colored_pieces(strong, kind).count_ones();
    let bishops = count(PieceType::Bishop);
    count(PieceType::Rook) + count(PieceType::Queen) > 0
        || bishops >= 2
        || (bishops == 1 && count(PieceType::Knight) > 0)
}

/// Bonus « mop-up » du camp `strong` quand le camp adverse n'a plus que son
/// roi ; 0 sinon, ou quand `strong` n'a pas de quoi mater sans promotion.
pub fn mop_up(board: &Board, strong: Color) -> Value {
    if !can_mate_bare_king(board, strong) {
        return 0;
    }
    let weak = !strong;
    let weak_king = board.king_square(weak);
    let strong_king = board.king_square(strong);
    let mut push = center_distance(weak_king);
    // Fou et cavalier seuls : le mat n'est possible que dans un coin de la
    // couleur du fou ; on y pousse le roi, en partant du coin opposé.
    let count = |kind| board.colored_pieces(strong, kind).count_ones();
    let only_bishop_and_knight = count(PieceType::Rook) + count(PieceType::Queen) == 0
        && count(PieceType::Bishop) == 1
        && count(PieceType::Knight) == 1
        && count(PieceType::Pawn) == 0;
    if only_bishop_and_knight {
        let corners = if board.colored_pieces(strong, PieceType::Bishop) & LIGHT_SQUARES != 0 {
            Square::A8.bb() | Square::H1.bb()
        } else {
            Square::A1.bb() | Square::H8.bb()
        };
        let corner_distance = squares(corners)
            .map(|corner| manhattan_distance(weak_king, corner))
            .min()
            .unwrap_or(0);
        push += 2 * (14 - corner_distance);
    }
    MOP_UP_EDGE * push + MOP_UP_KINGS * (14 - manhattan_distance(strong_king, weak_king))
}

/// Nombre de pas, en colonnes et en rangées, qui séparent `sq` du carré
/// central d4-e4-d5-e5 : de 0 (au centre) à 6 (dans un coin).
fn center_distance(sq: Square) -> Value {
    let file = sq.file() as Value;
    let rank = sq.rank() as Value;
    (3 - file).max(file - 4) + (3 - rank).max(rank - 4)
}

/// Distance de Manhattan : colonnes plus rangées.
fn manhattan_distance(a: Square, b: Square) -> Value {
    (a.file() as Value - b.file() as Value).abs() + (a.rank() as Value - b.rank() as Value).abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{evaluate, evaluate_detailed};

    fn board(fen: &str) -> Board {
        Board::from_fen(fen).unwrap_or_else(|err| panic!("{fen} : {err}"))
    }

    #[test]
    fn distances() {
        assert_eq!(center_distance(Square::D4), 0);
        assert_eq!(center_distance(Square::E5), 0);
        assert_eq!(center_distance(Square::A1), 6);
        assert_eq!(center_distance(Square::H8), 6);
        assert_eq!(center_distance(Square::B7), 4);
        assert_eq!(manhattan_distance(Square::A1, Square::H8), 14);
        assert_eq!(manhattan_distance(Square::E4, Square::C5), 3);
    }

    #[test]
    fn insufficient_material_is_a_draw() {
        for fen in [
            "8/8/3k4/8/8/8/8/3NK3 w - - 0 1",    // cavalier
            "8/8/3k4/8/8/8/8/3BK3 w - - 0 1",    // fou
            "8/8/3k4/8/8/8/8/1N2K1N1 w - - 0 1", // deux cavaliers
            "8/8/3k4/8/8/2p5/8/3BK3 w - - 0 1",  // fou contre pion
            "8/8/3k4/8/2b5/8/8/3BK3 w - - 0 1",  // fou contre fou
            "8/8/3k4/8/8/8/8/4K3 w - - 0 1",     // rois seuls
        ] {
            let detail = evaluate_detailed(&board(fen));
            assert_eq!(detail.value, 0, "{fen}");
            assert_eq!(evaluate(&board(fen)), 0, "{fen}");
        }
    }

    #[test]
    fn winning_material_is_not_scaled() {
        for fen in [
            "8/8/3k4/8/8/8/8/Q3K3 w - - 0 1",   // dame
            "8/8/3k4/8/8/8/8/R3K3 w - - 0 1",   // tour
            "8/8/3k4/8/8/8/8/2B1KB2 w - - 0 1", // deux fous
            "8/8/3k4/8/8/8/8/2N1KB2 w - - 0 1", // fou et cavalier
            "8/8/3k4/8/8/8/3P4/3NK3 w - - 0 1", // cavalier et pion
        ] {
            assert_eq!(
                scale_factor(&board(fen), Color::White),
                SCALE_NORMAL,
                "{fen}"
            );
        }
    }

    #[test]
    fn hard_to_win_endings_are_scaled_down() {
        // Tour contre fou, tour et fou contre tour : sans pion, l'avance ne
        // suffit en général pas.
        for fen in [
            "8/8/3k4/8/2b5/8/8/R3K3 w - - 0 1",
            "3rk3/8/8/8/8/8/8/R1B1K3 w - - 0 1",
        ] {
            let board = board(fen);
            assert_eq!(
                scale_factor(&board, Color::White),
                SCALE_HARD_TO_WIN,
                "{fen}"
            );
            let detail = evaluate_detailed(&board);
            assert_eq!(detail.scale, SCALE_HARD_TO_WIN, "{fen}");
            assert!(
                detail.value > 0 && detail.value < 100,
                "{fen} : {}",
                detail.value
            );
        }
    }

    #[test]
    fn opposite_colored_bishops_are_drawish() {
        // Fou d5 (case blanche) contre fou c3 (case noire), un pion de plus.
        let opposite = board("4k3/5p2/8/3b4/8/2B5/5PP1/6K1 w - - 0 40");
        assert_eq!(
            scale_factor(&opposite, Color::White),
            SCALE_OPPOSITE_BISHOPS
        );
        // Fous de même couleur (d5 et e4 sont blanches) : rien ne change.
        let same = board("4k3/5p2/8/3b4/4B3/8/5PP1/6K1 w - - 0 40");
        assert_eq!(scale_factor(&same, Color::White), SCALE_NORMAL);
        // Avec une tour de chaque côté en plus : rien ne change non plus.
        let rooks = board("r3k3/5p2/8/3b4/8/2B5/5PP1/R5K1 w - - 0 40");
        assert_eq!(scale_factor(&rooks, Color::White), SCALE_NORMAL);
    }

    #[test]
    fn mop_up_pushes_the_lone_king_to_the_edge() {
        // Dame contre roi seul : roi noir au centre (d5) ou au bord (a2), à la
        // même distance du roi blanc e1 (5 pas en colonnes et rangées).
        let center = board("8/7Q/8/3k4/8/8/8/4K3 b - - 0 1");
        let edge = board("8/7Q/8/8/8/8/k7/4K3 b - - 0 1");
        assert!(mop_up(&edge, Color::White) > mop_up(&center, Color::White));
        // Le roi blanc qui s'approche est récompensé.
        let closer = board("8/7Q/8/3k4/8/3K4/8/8 b - - 0 1");
        assert!(mop_up(&closer, Color::White) > mop_up(&center, Color::White));
        // Il n'y a rien à pousser si le camp faible garde une pièce ou un pion.
        assert_eq!(
            mop_up(&board("8/7Q/8/3k4/8/p7/8/4K3 b - - 0 1"), Color::White),
            0
        );
        assert_eq!(mop_up(&center, Color::Black), 0);
    }

    #[test]
    fn mop_up_needs_mating_material() {
        assert_eq!(
            mop_up(&board("8/8/3k4/8/8/8/8/3NK3 w - - 0 1"), Color::White),
            0
        );
        assert_eq!(
            mop_up(&board("8/8/3k4/8/8/8/8/1N2K1N1 w - - 0 1"), Color::White),
            0
        );
        assert!(mop_up(&board("8/8/3k4/8/8/8/8/2B1KB2 w - - 0 1"), Color::White) > 0);
        assert!(mop_up(&board("8/8/3k4/8/8/8/8/R3K3 w - - 0 1"), Color::White) > 0);
    }

    #[test]
    fn mating_material_against_a_bare_king() {
        let cases = [
            ("8/8/3k4/8/8/8/8/3NK3 w - - 0 1", false),
            ("8/8/3k4/8/8/8/8/1N2K1N1 w - - 0 1", false),
            ("8/8/3k4/8/8/8/8/3BK3 w - - 0 1", false),
            // Un pion ne mate qu'après sa promotion.
            ("8/8/3k4/8/8/8/4P3/4K3 w - - 0 1", false),
            ("8/8/3k4/8/8/8/8/2B1KB2 w - - 0 1", true),
            ("8/8/3k4/8/8/8/8/2N1KB2 w - - 0 1", true),
            ("8/8/3k4/8/8/8/8/R3K3 w - - 0 1", true),
            ("8/8/3k4/8/8/8/8/4KQ2 w - - 0 1", true),
            // Le roi noir n'est pas seul.
            ("8/8/3k4/3p4/8/8/8/R3K3 w - - 0 1", false),
        ];
        for (fen, expected) in cases {
            let position = board(fen);
            assert_eq!(
                can_mate_bare_king(&position, Color::White),
                expected,
                "{fen}"
            );
            assert!(!can_mate_bare_king(&position, Color::Black), "{fen}");
        }
    }

    #[test]
    fn bishop_and_knight_mate_in_the_bishop_corner() {
        // Fou f1 sur case blanche : le mat se donne en a8 ou en h1, pas en h8.
        // Le roi noir est poussé vers le bon coin.
        let right_corner = board("k7/8/8/8/8/8/8/2N1KB2 b - - 0 1");
        let wrong_corner = board("7k/8/8/8/8/8/8/2N1KB2 b - - 0 1");
        assert!(mop_up(&right_corner, Color::White) > mop_up(&wrong_corner, Color::White));
        // Le coin opposé vaut quand même mieux que le centre.
        let center = board("8/8/8/4k3/8/8/8/2N1KB2 b - - 0 1");
        assert!(mop_up(&wrong_corner, Color::White) > mop_up(&center, Color::White));
    }
}
