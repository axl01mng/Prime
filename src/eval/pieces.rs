//! Pièces : mobilité des cavaliers, fous, tours et dames, paire de fous,
//! tours sur colonne ouverte ou demi-ouverte. Le parcours des attaques qui
//! mesure la mobilité recense aussi celles qui touchent la zone du roi adverse
//! (voir `king`).

use super::king::{self, KingAttack};
use super::Score;
use crate::attacks::{
    bishop_attacks, knight_attacks, pawn_attacks_bb, queen_attacks, rook_attacks,
};
use crate::bitboard::{file_bb, squares, Bitboard, DARK_SQUARES, LIGHT_SQUARES};
use crate::board::Board;
use crate::types::{Color, PieceType, Square};

/// Mobilité de chaque type de pièce, dans l'ordre de [`PieceType::index`] :
/// bonus par case accessible, et nombre de cases d'une mobilité ordinaire,
/// pour laquelle le bonus est nul. Le pion et le roi n'en ont pas.
const MOBILITY: [(Score, i32); 6] = [
    (Score::ZERO, 0),
    (Score::new(4, 4), 4),  // cavalier : de 0 à 8 cases
    (Score::new(5, 5), 6),  // fou : de 0 à 13 cases
    (Score::new(2, 4), 7),  // tour : de 0 à 14 cases
    (Score::new(1, 2), 13), // dame : de 0 à 27 cases
    (Score::ZERO, 0),
];

/// Deux fous, sur des cases de couleurs différentes.
pub const BISHOP_PAIR: Score = Score::new(30, 50);
/// Tour sur une colonne sans pion.
pub const ROOK_OPEN_FILE: Score = Score::new(20, 10);
/// Tour sur une colonne sans pion de son camp, mais avec un pion adverse.
pub const ROOK_HALF_OPEN_FILE: Score = Score::new(10, 5);

/// Termes des pièces d'un camp, de son point de vue.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceTerms {
    /// Mobilité.
    pub mobility: Score,
    /// Paire de fous et tours sur colonne ouverte.
    pub bonus: Score,
    /// Bonus de l'attaque sur le roi adverse (voir [`KingAttack::bonus`]).
    pub king_attack: Score,
}

/// Évalue les pièces du camp `us`.
pub fn evaluate(board: &Board, us: Color) -> PieceTerms {
    let them = !us;
    let occupied = board.occupied();
    let own_pawns = board.colored_pieces(us, PieceType::Pawn);
    let enemy_pawns = board.colored_pieces(them, PieceType::Pawn);
    let mut scan = Scan {
        // Une case occupée par son propre camp, ou attaquée par un pion
        // adverse, ne compte pas dans la mobilité.
        area: !board.colors(us) & !pawn_attacks_bb(them, enemy_pawns),
        zone: king::zone(board.king_square(them)),
        mobility: Score::ZERO,
        attack: KingAttack::default(),
    };
    let pieces = |kind| board.colored_pieces(us, kind);
    scan.pieces(pieces(PieceType::Knight), PieceType::Knight, knight_attacks);
    scan.pieces(pieces(PieceType::Bishop), PieceType::Bishop, |sq| {
        bishop_attacks(sq, occupied)
    });
    scan.pieces(pieces(PieceType::Rook), PieceType::Rook, |sq| {
        rook_attacks(sq, occupied)
    });
    scan.pieces(pieces(PieceType::Queen), PieceType::Queen, |sq| {
        queen_attacks(sq, occupied)
    });

    let mut bonus = Score::ZERO;
    let bishops = pieces(PieceType::Bishop);
    if bishops & LIGHT_SQUARES != 0 && bishops & DARK_SQUARES != 0 {
        bonus += BISHOP_PAIR;
    }
    for sq in squares(pieces(PieceType::Rook)) {
        let file = file_bb(sq.file());
        if file & own_pawns == 0 {
            bonus += if file & enemy_pawns == 0 {
                ROOK_OPEN_FILE
            } else {
                ROOK_HALF_OPEN_FILE
            };
        }
    }

    PieceTerms {
        mobility: scan.mobility,
        bonus,
        king_attack: scan.attack.bonus(),
    }
}

/// Parcours des attaques des pièces d'un camp.
struct Scan {
    /// Cases qui comptent pour la mobilité.
    area: Bitboard,
    /// Zone du roi adverse.
    zone: Bitboard,
    mobility: Score,
    attack: KingAttack,
}

impl Scan {
    /// Ajoute la mobilité et les attaques sur le roi adverse des pièces de
    /// type `kind` placées sur `pieces`, dont `attacks_of` donne les attaques.
    #[inline(always)]
    fn pieces(
        &mut self,
        pieces: Bitboard,
        kind: PieceType,
        attacks_of: impl Fn(Square) -> Bitboard,
    ) {
        let (weight, baseline) = MOBILITY[kind.index()];
        for sq in squares(pieces) {
            let attacks = attacks_of(sq);
            self.mobility += weight * ((attacks & self.area).count_ones() as i32 - baseline);
            self.attack.add(kind, attacks & self.zone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(fen: &str, color: Color) -> PieceTerms {
        evaluate(&Board::from_fen(fen).unwrap(), color)
    }

    fn mobility(kind: PieceType, squares: i32) -> Score {
        let (weight, baseline) = MOBILITY[kind.index()];
        weight * (squares - baseline)
    }

    #[test]
    fn mobility_counts_the_safe_squares() {
        // Cavalier en d4 : ses 8 cases sont libres.
        let free = terms("4k3/8/8/8/3N4/8/8/4K3 w - - 0 1", Color::White);
        assert_eq!(free.mobility, mobility(PieceType::Knight, 8));
        // Le pion noir d7 contrôle c6 et e6 ; le pion blanc c2 occupe une case.
        let restricted = terms("4k3/3p4/8/8/3N4/8/2P5/4K3 w - - 0 1", Color::White);
        assert_eq!(restricted.mobility, mobility(PieceType::Knight, 5));
        // Un cavalier dans le coin ne voit que 2 cases : malus.
        let corner = terms("4k3/8/8/8/8/8/8/N3K3 w - - 0 1", Color::White);
        assert_eq!(corner.mobility, mobility(PieceType::Knight, 2));
        assert!(corner.mobility.mg < 0);
    }

    #[test]
    fn sliders_are_blocked_by_pieces() {
        // Tour a1 : 7 cases jusqu'à a8, puis b1 avant son propre fou c1. Le
        // fou c1 est enfermé par ses pions b2 et d2.
        let fen = "4k3/8/8/8/8/8/1P1P4/R1B1K3 w - - 0 1";
        let expected = mobility(PieceType::Rook, 8) + mobility(PieceType::Bishop, 0);
        assert_eq!(terms(fen, Color::White).mobility, expected);
    }

    #[test]
    fn bishop_pair() {
        // c1 et f1 : une case noire, une case blanche.
        let pair = terms("4k3/8/8/8/8/8/8/2B1KB2 w - - 0 1", Color::White);
        assert_eq!(pair.bonus, BISHOP_PAIR);
        // c1 et g1 sont deux cases noires : ce n'est pas une paire de fous.
        let same_color = terms("4k3/8/8/8/8/8/8/2B1K1B1 w - - 0 1", Color::White);
        assert_eq!(same_color.bonus, Score::ZERO);
    }

    #[test]
    fn rooks_on_open_and_half_open_files() {
        // a1 : colonne demi-ouverte (pion noir a7) ; c1 : colonne ouverte ;
        // h1 : derrière son propre pion h2.
        let fen = "4k3/p7/8/8/8/8/7P/R1R1K2R w - - 0 1";
        assert_eq!(
            terms(fen, Color::White).bonus,
            ROOK_HALF_OPEN_FILE + ROOK_OPEN_FILE
        );
    }

    #[test]
    fn attacks_on_the_enemy_king_are_collected() {
        // Dame h5 et cavalier g5 visent f7 et h7, dans la zone du roi g8.
        let attack = "r1bq1rk1/pppp1ppp/2n5/6NQ/8/8/PPPP1PPP/RNB1K2R w KQ - 0 1";
        assert!(terms(attack, Color::White).king_attack.mg > 0);
        // Le cavalier seul ne suffit pas : il faut deux attaquants.
        let lone = "r1bq1rk1/pppp1ppp/2n5/6N1/8/8/PPPP1PPP/RNB1K2R w KQ - 0 1";
        assert_eq!(terms(lone, Color::White).king_attack, Score::ZERO);
    }
}
