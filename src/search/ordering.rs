//! Tri des coups.
//!
//! L'élagage alpha-bêta coupe d'autant plus tôt que le meilleur coup est
//! essayé en premier. L'ordre retenu :
//! 1. le coup de la table de transposition (le meilleur coup trouvé lors
//!    d'une recherche précédente de la même position) ;
//! 2. les prises et les promotions en dame, par MVV-LVA (« most valuable
//!    victim, least valuable attacker ») : d'abord la victime la plus
//!    précieuse, et à victime égale l'attaquant le moins précieux ;
//! 3. les coups tranquilles, dans l'ordre de la génération ;
//! 4. les sous-promotions tranquilles, presque toujours inutiles.
//!
//! Les coups sont tirés un par un (tri par sélection paresseux) : après une
//! coupure, les coups restants n'ont jamais besoin d'être triés.

use crate::board::Board;
use crate::eval::piece_value;
use crate::moves::{Move, MoveList, MAX_MOVES};
use crate::types::PieceType;

/// Note du coup de la table de transposition.
const TT_MOVE: i32 = 1 << 30;

/// Base des prises et promotions, au-dessus de tous les coups tranquilles.
const TACTICAL: i32 = 1 << 20;

/// Note d'une sous-promotion tranquille, sous les coups tranquilles (notés 0).
const UNDERPROMOTION: i32 = -1;

/// Vrai pour une prise ou une promotion en dame : les coups examinés par la
/// recherche de quiescence.
#[inline]
pub fn is_tactical(mv: Move) -> bool {
    mv.is_capture() || mv.promotion() == Some(PieceType::Queen)
}

/// Note MVV-LVA d'une prise ou d'une promotion en dame : 16 fois le gain
/// matériel immédiat (valeur de la victime, plus celui de la promotion), moins
/// le rang de l'attaquant (pion 0 … roi 5).
pub fn mvv_lva(board: &Board, mv: Move) -> i32 {
    let attacker = board
        .piece_on(mv.from())
        .expect("une pièce sur la case de départ")
        .kind;
    let victim = if mv.is_en_passant() {
        piece_value(PieceType::Pawn)
    } else {
        board
            .piece_on(mv.to())
            .map_or(0, |piece| piece_value(piece.kind))
    };
    let promotion = match mv.promotion() {
        Some(PieceType::Queen) => piece_value(PieceType::Queen) - piece_value(PieceType::Pawn),
        _ => 0,
    };
    16 * (victim + promotion) - attacker.index() as i32
}

/// Note d'un coup : plus elle est haute, plus tôt il est essayé.
fn score(board: &Board, mv: Move, tt_move: Option<Move>) -> i32 {
    if tt_move == Some(mv) {
        TT_MOVE
    } else if is_tactical(mv) {
        TACTICAL + mvv_lva(board, mv)
    } else if mv.is_promotion() {
        UNDERPROMOTION
    } else {
        0
    }
}

/// Coups notés, rendus du meilleur au moins bon.
pub struct MovePicker {
    moves: MoveList,
    scores: [i32; MAX_MOVES],
    next: usize,
}

impl MovePicker {
    /// Tous les coups de `moves`, le coup `tt_move` (s'il en fait partie) en
    /// premier.
    pub fn new(board: &Board, moves: &MoveList, tt_move: Option<Move>) -> MovePicker {
        MovePicker::filtered(board, moves, tt_move, |_| true)
    }

    /// Seulement les prises et promotions en dame (recherche de quiescence).
    pub fn tactical(board: &Board, moves: &MoveList) -> MovePicker {
        MovePicker::filtered(board, moves, None, is_tactical)
    }

    fn filtered(
        board: &Board,
        moves: &MoveList,
        tt_move: Option<Move>,
        keep: impl Fn(Move) -> bool,
    ) -> MovePicker {
        let mut picker = MovePicker {
            moves: MoveList::new(),
            scores: [0; MAX_MOVES],
            next: 0,
        };
        for &mv in moves.iter().filter(|&&mv| keep(mv)) {
            picker.scores[picker.moves.len()] = score(board, mv, tt_move);
            picker.moves.push(mv);
        }
        picker
    }
}

impl Iterator for MovePicker {
    type Item = Move;

    /// Le meilleur coup restant. À note égale, l'ordre de la génération est
    /// conservé.
    fn next(&mut self) -> Option<Move> {
        let remaining = &self.scores[self.next..self.moves.len()];
        let (offset, _) = remaining
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|&(_, &score)| score)?;
        let best = self.next + offset;
        // Décale les coups intermédiaires d'un cran plutôt que d'échanger :
        // les coups de même note gardent leur ordre relatif.
        self.moves[self.next..=best].rotate_right(1);
        self.scores[self.next..=best].rotate_right(1);
        let mv = self.moves[self.next];
        self.next += 1;
        Some(mv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(fen: &str, tt_move: Option<&str>) -> Vec<String> {
        let board = Board::from_fen(fen).unwrap();
        let tt_move = tt_move.map(|text| board.parse_uci_move(text).unwrap());
        MovePicker::new(&board, &board.legal_moves(), tt_move)
            .map(|mv| mv.to_string())
            .collect()
    }

    // Les blancs peuvent prendre la dame d5 avec le pion e4, le cavalier c3
    // ou la dame d1 ; ou prendre le pion b5 avec le cavalier c3 ou le fou e2.
    const CAPTURES: &str = "4k3/8/8/1p1q4/4P3/2N5/4B3/3QK3 w - - 0 1";

    #[test]
    fn most_valuable_victim_then_least_valuable_attacker() {
        let moves = order(CAPTURES, None);
        assert_eq!(&moves[..5], ["e4d5", "c3d5", "d1d5", "c3b5", "e2b5"]);
        // Puis les coups tranquilles.
        let board = Board::from_fen(CAPTURES).unwrap();
        for text in &moves[5..] {
            assert!(!board.parse_uci_move(text).unwrap().is_capture(), "{text}");
        }
    }

    #[test]
    fn the_tt_move_comes_first() {
        let moves = order(CAPTURES, Some("e1f2"));
        assert_eq!(moves[0], "e1f2");
        assert_eq!(moves[1], "e4d5");
        assert_eq!(moves.len(), order(CAPTURES, None).len());
    }

    #[test]
    fn promotions() {
        // Promotion en dame avant les coups tranquilles, sous-promotions à la
        // fin ; la prise-promotion en dame d'abord.
        let moves = order("1r2k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
        assert_eq!(&moves[..2], ["a7b8q", "a7a8q"]);
        assert_eq!(moves[moves.len() - 3..], ["a7a8r", "a7a8b", "a7a8n"]);
        // Les prises-sous-promotions restent des prises (victime : une tour).
        let b8n = moves.iter().position(|mv| mv == "a7b8n").unwrap();
        let king = moves.iter().position(|mv| mv.starts_with("e1")).unwrap();
        assert!(b8n < king);
    }

    #[test]
    fn en_passant_takes_a_pawn() {
        let board = Board::from_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
        let mv = board.parse_uci_move("e5d6").unwrap();
        assert_eq!(mvv_lva(&board, mv), 16 * 100);
    }

    #[test]
    fn tactical_picker_keeps_captures_and_queen_promotions() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let moves: Vec<String> = MovePicker::tactical(&board, &board.legal_moves())
            .map(|mv| mv.to_string())
            .collect();
        assert_eq!(moves, ["e4d5", "c3d5", "d1d5", "c3b5", "e2b5"]);
    }
}
