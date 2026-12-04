//! Structure de pions : pénalités des pions doublés, isolés et arriérés,
//! bonus des pions passés.

use super::{distance, forward_ranks, relative_rank, Score, Value};
use crate::attacks::pawn_attacks_bb;
use crate::bitboard::{file_bb, squares, Bitboard, FILE_A, FILE_H};
use crate::board::Board;
use crate::types::{Color, PieceType};

/// Pion doublé : un autre pion de son camp le précède sur sa colonne.
pub const DOUBLED: Score = Score::new(-10, -20);
/// Pion isolé : aucun pion de son camp sur les colonnes voisines.
pub const ISOLATED: Score = Score::new(-10, -15);
/// Pion arriéré : les pions de son camp des colonnes voisines l'ont tous
/// dépassé, et un pion adverse contrôle la case devant lui. Aucun pion ne peut
/// le défendre, et il ne peut avancer sans être pris.
pub const BACKWARD: Score = Score::new(-8, -10);

/// Bonus d'un pion passé (aucun pion adverse devant lui, ni sur sa colonne ni
/// sur les colonnes voisines) selon sa rangée, vue de son camp : l'indice 1
/// est la 2ᵉ rangée, l'indice 6 la 7ᵉ.
pub const PASSED: [Score; 8] = [
    Score::new(0, 0),
    Score::new(2, 8),
    Score::new(5, 12),
    Score::new(10, 20),
    Score::new(20, 35),
    Score::new(35, 60),
    Score::new(55, 100),
    Score::new(0, 0),
];

/// En finale, un pion passé vaut d'autant plus que le roi adverse est loin de
/// la case devant lui, et que son propre roi en est proche. Chaque distance
/// (plafonnée à [`KING_DISTANCE_CAP`]) a son poids ; leur différence est
/// multipliée par un facteur qui croît avec la rangée du pion.
const ENEMY_KING_WEIGHT: Value = 4;
const OWN_KING_WEIGHT: Value = 2;
const KING_DISTANCE_CAP: Value = 5;
const KING_DISTANCE_FACTOR: [Value; 8] = [0, 0, 0, 1, 2, 3, 4, 0];

/// Termes de pions d'un camp, de son point de vue.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PawnTerms {
    /// Pions doublés, isolés et arriérés.
    pub structure: Score,
    /// Pions passés.
    pub passed: Score,
}

/// Évalue les pions du camp `us`.
pub fn evaluate(board: &Board, us: Color) -> PawnTerms {
    let them = !us;
    let own = board.colored_pieces(us, PieceType::Pawn);
    let enemy = board.colored_pieces(them, PieceType::Pawn);
    let enemy_attacks = pawn_attacks_bb(them, enemy);
    let own_king = board.king_square(us);
    let enemy_king = board.king_square(them);
    let forward = match us {
        Color::White => 8,
        Color::Black => -8,
    };

    let mut terms = PawnTerms::default();
    for sq in squares(own) {
        let ahead = forward_ranks(us, sq.rank());
        let file = file_bb(sq.file());
        let neighbours = adjacent_files(file);
        // Case devant le pion : un pion n'est jamais sur la dernière rangée.
        let stop = sq.offset(forward);

        let doubled = own & file & ahead != 0;
        if doubled {
            terms.structure += DOUBLED;
        }
        if own & neighbours == 0 {
            terms.structure += ISOLATED;
        } else if own & neighbours & !ahead == 0 && enemy_attacks & stop.bb() != 0 {
            terms.structure += BACKWARD;
        }

        // Des pions doublés, seul celui de tête peut être passé.
        if !doubled && enemy & (file | neighbours) & ahead == 0 {
            let rank = relative_rank(us, sq);
            let enemy_distance = distance(enemy_king, stop).min(KING_DISTANCE_CAP);
            let own_distance = distance(own_king, stop).min(KING_DISTANCE_CAP);
            let kings = KING_DISTANCE_FACTOR[rank]
                * (ENEMY_KING_WEIGHT * enemy_distance - OWN_KING_WEIGHT * own_distance);
            terms.passed += PASSED[rank] + Score::new(0, kings);
        }
    }
    terms
}

/// Colonnes voisines de celles de `files`.
#[inline]
fn adjacent_files(files: Bitboard) -> Bitboard {
    ((files & !FILE_H) << 1) | ((files & !FILE_A) >> 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitboard::{FILE_B, FILE_C, FILE_D, FILE_G};

    fn terms(fen: &str, color: Color) -> PawnTerms {
        evaluate(&Board::from_fen(fen).unwrap(), color)
    }

    #[test]
    fn neighbouring_files() {
        assert_eq!(adjacent_files(FILE_A), FILE_B);
        assert_eq!(adjacent_files(FILE_H), FILE_G);
        assert_eq!(adjacent_files(FILE_C), FILE_B | FILE_D);
    }

    #[test]
    fn doubled_and_isolated_pawns() {
        // a2 et a3 : a2 est doublé (a3 le précède), les deux sont isolés.
        let doubled = terms("4k3/8/8/8/8/P7/P7/4K3 w - - 0 1", Color::White);
        assert_eq!(doubled.structure, DOUBLED + ISOLATED * 2);
        // b2, c2, d2 se soutiennent : aucune pénalité.
        let chain = terms("4k3/8/8/8/8/8/1PPP4/4K3 w - - 0 1", Color::White);
        assert_eq!(chain.structure, Score::ZERO);
    }

    #[test]
    fn backward_pawn() {
        // d3 : son voisin c4 l'a dépassé et le pion noir e5 contrôle d4. Le
        // pion noir e5, seul de son camp, est isolé.
        let fen = "4k3/8/8/4p3/2P5/3P4/8/4K3 w - - 0 1";
        assert_eq!(terms(fen, Color::White).structure, BACKWARD);
        assert_eq!(terms(fen, Color::Black).structure, ISOLATED);
        // Sans pion noir pour contrôler d4, d3 peut avancer : pas arriéré.
        let free = "4k3/8/8/8/2P5/3P4/8/4K3 w - - 0 1";
        assert_eq!(terms(free, Color::White).structure, Score::ZERO);
    }

    #[test]
    fn passed_pawns() {
        // c4 est passé : aucun pion noir devant lui sur les colonnes b, c, d.
        // d3 ne l'est pas (e5), e5 non plus (d3). La case devant c4 est c5 :
        // le roi noir (e8) en est à 3 coups de roi, le roi blanc (e1) à 4.
        let fen = "4k3/8/8/4p3/2P5/3P4/8/4K3 w - - 0 1";
        let kings = KING_DISTANCE_FACTOR[3] * (ENEMY_KING_WEIGHT * 3 - OWN_KING_WEIGHT * 4);
        assert_eq!(
            terms(fen, Color::White).passed,
            PASSED[3] + Score::new(0, kings)
        );
        assert_eq!(terms(fen, Color::Black).passed, Score::ZERO);
        // Le pion de queue de deux pions doublés n'est pas compté. Devant a3,
        // la case a4 est à 4 coups de roi de chacun des rois.
        let doubled = "4k3/8/8/8/8/P7/P7/4K3 w - - 0 1";
        let kings = KING_DISTANCE_FACTOR[2] * (ENEMY_KING_WEIGHT * 4 - OWN_KING_WEIGHT * 4);
        assert_eq!(
            terms(doubled, Color::White).passed,
            PASSED[2] + Score::new(0, kings)
        );
    }

    #[test]
    fn passed_pawns_are_worth_more_as_they_advance() {
        for rank in 1..6 {
            assert!(PASSED[rank + 1].mg > PASSED[rank].mg);
            assert!(PASSED[rank + 1].eg > PASSED[rank].eg);
        }
        let on_4th = terms("4k3/8/8/8/3P4/8/8/4K3 w - - 0 1", Color::White);
        let on_6th = terms("4k3/8/3P4/8/8/8/8/4K3 w - - 0 1", Color::White);
        assert!(on_6th.passed.eg > on_4th.passed.eg);
    }

    #[test]
    fn kings_escort_or_stop_passed_pawns_in_the_endgame() {
        // Pion passé b6 : roi noir loin (h8) ou devant le pion (b8).
        let far = terms("7k/8/1P6/8/8/8/8/4K3 w - - 0 1", Color::White);
        let near = terms("1k6/8/1P6/8/8/8/8/4K3 w - - 0 1", Color::White);
        assert!(far.passed.eg > near.passed.eg);
        assert_eq!(far.passed.mg, near.passed.mg);
        // Roi blanc qui escorte le pion (c6) ou resté loin (h1).
        let escorted = terms("7k/8/1PK5/8/8/8/8/8 w - - 0 1", Color::White);
        let alone = terms("7k/8/1P6/8/8/8/8/7K w - - 0 1", Color::White);
        assert!(escorted.passed.eg > alone.passed.eg);
    }

    #[test]
    fn black_pawns_mirror_white_pawns() {
        for fen in [
            "4k3/8/8/4p3/2P5/3P4/8/4K3 w - - 0 1",
            "4k3/1p3pp1/p2p4/3P4/2P2P1p/P7/6PP/4K3 w - - 0 30",
            "7k/8/1P6/8/8/8/8/4K3 w - - 0 1",
        ] {
            let mirrored = super::super::mirror_fen(fen);
            assert_eq!(terms(fen, Color::White), terms(&mirrored, Color::Black));
            assert_eq!(terms(fen, Color::Black), terms(&mirrored, Color::White));
        }
    }
}
