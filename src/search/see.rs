//! Évaluation statique des échanges (SEE, « static exchange evaluation »).
//!
//! Avant de jouer une prise, la recherche veut savoir si elle gagne du
//! matériel une fois tous les échanges joués sur la case d'arrivée. La SEE
//! répond sans jouer les coups : chaque camp reprend à tour de rôle sur cette
//! case, toujours avec sa pièce la moins précieuse, et peut s'arrêter dès que
//! continuer lui ferait perdre. Une pièce qui attaque à travers une autre (une
//! tour derrière une tour, une dame derrière un fou…) entre en jeu quand
//! celle de devant est partie.
//!
//! La SEE ne regarde que la case de l'échange : elle ignore les clouages, les
//! échecs et les menaces ailleurs sur l'échiquier. C'est une estimation,
//! rapide, qui sert à trier les prises et à écarter celles qui perdent du
//! matériel.

use crate::attacks::{bishop_attacks, rook_attacks};
use crate::bitboard::Bitboard;
use crate::board::Board;
use crate::eval::{piece_value, Value};
use crate::moves::Move;
use crate::types::PieceType;

/// Pièces qui peuvent reprendre, de la moins précieuse à la plus précieuse
/// (le roi à part).
const RECAPTURERS: [PieceType; 5] = [
    PieceType::Pawn,
    PieceType::Knight,
    PieceType::Bishop,
    PieceType::Rook,
    PieceType::Queen,
];

/// Valeur de la pièce prise par `mv` (0 pour un coup tranquille).
#[inline]
pub fn captured_value(board: &Board, mv: Move) -> Value {
    if mv.is_en_passant() {
        piece_value(PieceType::Pawn)
    } else {
        board
            .piece_on(mv.to())
            .map_or(0, |piece| piece_value(piece.kind))
    }
}

/// Vrai si le coup `mv` gagne au moins `threshold` centipions une fois les
/// échanges joués sur sa case d'arrivée. Un seuil négatif accepte une perte
/// limitée : `see_ge(board, mv, -100)` est vrai si le coup perd au plus un
/// pion.
///
/// Le roque, la prise en passant et les promotions comptent comme des coups
/// qui ne gagnent ni ne perdent rien.
pub fn see_ge(board: &Board, mv: Move, threshold: Value) -> bool {
    if mv.is_castle() || mv.is_en_passant() || mv.is_promotion() {
        return 0 >= threshold;
    }
    let from = mv.from();
    let to = mv.to();

    // `swap` est le bilan du camp qui vient de prendre, seuil déduit, si
    // l'adversaire ne reprend pas ; il change de camp à chaque prise.
    let mut swap = captured_value(board, mv) - threshold;
    if swap < 0 {
        // Même sans reprise, le compte n'y est pas.
        return false;
    }
    let mover = board
        .piece_on(from)
        .expect("une pièce sur la case de départ")
        .kind;
    swap = piece_value(mover) - swap;
    if swap <= 0 {
        // Même en perdant la pièce qui a pris, le compte y est.
        return true;
    }

    let mut occupied = board.occupied() ^ from.bb() ^ to.bb();
    let diagonal = board.pieces(PieceType::Bishop) | board.pieces(PieceType::Queen);
    let straight = board.pieces(PieceType::Rook) | board.pieces(PieceType::Queen);
    let mut attackers = board.attackers_to(to, occupied);
    let mut side = board.side_to_move();
    // Vrai si le camp qui a pris en premier atteint le seuil, quand
    // l'échange s'arrête ici.
    let mut result = true;
    loop {
        side = !side;
        // Les pièces déjà prises ou parties ne comptent plus.
        attackers &= occupied;
        let ours = attackers & board.colors(side);
        if ours == 0 {
            break;
        }
        result = !result;
        let Some(kind) = RECAPTURERS
            .into_iter()
            .find(|&kind| ours & board.pieces(kind) != 0)
        else {
            // Seul le roi peut reprendre : il ne le peut que si l'adversaire
            // n'a plus aucune pièce sur la case.
            return if attackers & board.colors(!side) != 0 {
                !result
            } else {
                result
            };
        };
        swap = piece_value(kind) - swap;
        if swap < Value::from(result) {
            break;
        }
        occupied ^= least_significant(ours & board.pieces(kind));
        // La pièce partie peut démasquer une pièce à longue portée.
        if matches!(kind, PieceType::Pawn | PieceType::Bishop | PieceType::Queen) {
            attackers |= bishop_attacks(to, occupied) & diagonal;
        }
        if matches!(kind, PieceType::Rook | PieceType::Queen) {
            attackers |= rook_attacks(to, occupied) & straight;
        }
    }
    result
}

/// La case occupée de plus petit index de `bb`, seule.
#[inline]
fn least_significant(bb: Bitboard) -> Bitboard {
    bb & bb.wrapping_neg()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mv(fen: &str, text: &str) -> (Board, Move) {
        let board = Board::from_fen(fen).unwrap();
        let mv = board
            .parse_uci_move(text)
            .unwrap_or_else(|| panic!("coup illégal : {text}"));
        (board, mv)
    }

    /// Le gain exact de `text` : le plus grand seuil atteint.
    fn see(fen: &str, text: &str) -> Value {
        let (board, mv) = mv(fen, text);
        let gain = (-2000..=2000)
            .rev()
            .find(|&threshold| see_ge(&board, mv, threshold))
            .unwrap();
        // Un seuil plus bas est atteint aussi, un seuil plus haut jamais.
        for threshold in [gain - 500, gain - 1, gain] {
            assert!(see_ge(&board, mv, threshold), "{text} {threshold}");
        }
        assert!(!see_ge(&board, mv, gain + 1), "{text}");
        gain
    }

    #[test]
    fn undefended_pieces_are_won() {
        // Dame d5 et pion b5 sans défense.
        let fen = "4k3/8/8/1p1q4/4P3/2N5/4B3/3QK3 w - - 0 1";
        assert_eq!(see(fen, "e4d5"), 900);
        assert_eq!(see(fen, "d1d5"), 900);
        assert_eq!(see(fen, "c3b5"), 100);
    }

    #[test]
    fn a_defended_piece_costs_the_capturer() {
        // Cavalier d5 défendu par le pion e6 : exd5 exd5 gagne 320 - 100.
        assert_eq!(see("4k3/8/4p3/3n4/4P3/8/8/4K3 w - - 0 1", "e4d5"), 220);
        // Pion d5 défendu par le pion e6 : Cxd5 exd5 perd 320 - 100.
        assert_eq!(see("4k3/8/4p3/3p4/8/2N5/8/4K3 w - - 0 1", "c3d5"), -220);
        // Fou contre cavalier défendu : 320 - 330.
        assert_eq!(see("4k3/8/4p3/3n4/8/1B6/8/4K3 w - - 0 1", "b3d5"), -10);
    }

    #[test]
    fn x_ray_attackers_join_the_exchange() {
        // Txd5 Txd5 Txd5 : la tour d1 reprend à travers la tour d2.
        assert_eq!(see("3r2k1/8/8/3p4/8/8/3R4/3RK3 w - - 0 1", "d2d5"), 100);
        // Sans elle, la tour est perdue.
        assert_eq!(see("3r2k1/8/8/3p4/8/8/3R4/4K3 w - - 0 1", "d2d5"), -400);
        // Le fou g2 prend d5, la dame h1 derrière lui ; le fou c6 reprend, la
        // dame b7 derrière lui. Si la dame blanche reprenait à son tour, la
        // dame noire la prendrait : les blancs s'arrêtent après Fxd5 Fxd5, et
        // perdent leur fou contre un pion.
        assert_eq!(
            see("6k1/1q6/2b5/3p4/8/8/6B1/K6Q w - - 0 1", "g2d5"),
            100 - 330
        );
    }

    #[test]
    fn the_king_recaptures_only_an_undefended_piece() {
        // Pion d5 défendu par le roi e6 seul : la tour est perdue.
        assert_eq!(see("8/8/4k3/3p4/8/8/8/3RK3 w - - 0 1", "d1d5"), -400);
        // Avec le fou b3 en soutien, le roi ne peut pas reprendre.
        assert_eq!(see("8/8/4k3/3p4/8/1B6/8/3RK3 w - - 0 1", "d1d5"), 100);
    }

    #[test]
    fn a_quiet_move_can_lose_its_piece() {
        // Cd5 offre le cavalier au pion e6 ; Cb5 ne risque rien.
        let fen = "4k3/8/4p3/8/8/2N5/8/4K3 w - - 0 1";
        assert_eq!(see(fen, "c3d5"), -320);
        assert_eq!(see(fen, "c3b5"), 0);
    }

    #[test]
    fn special_moves_count_as_even() {
        assert_eq!(see("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6"), 0);
        assert_eq!(see("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8q"), 0);
        assert_eq!(see("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1", "e1g1"), 0);
    }

    #[test]
    fn captured_values() {
        let (board, capture) = mv("4k3/8/4p3/3n4/4P3/8/8/4K3 w - - 0 1", "e4d5");
        assert_eq!(captured_value(&board, capture), 320);
        let (board, quiet) = mv("4k3/8/4p3/3n4/4P3/8/8/4K3 w - - 0 1", "e4e5");
        assert_eq!(captured_value(&board, quiet), 0);
        let (board, en_passant) = mv("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6");
        assert_eq!(captured_value(&board, en_passant), 100);
    }
}
