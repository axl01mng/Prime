//! Génération des coups légaux.
//!
//! Plutôt que de produire des coups pseudo-légaux puis de vérifier après coup
//! que le roi n'est pas en prise, on calcule d'abord :
//! - les pièces adverses qui donnent échec (`checkers`) ;
//! - nos pièces clouées sur notre roi (`pinned`) ;
//!
//! et l'on restreint directement les destinations :
//! - en double échec, seul le roi peut bouger ;
//! - en échec simple, les autres pièces doivent prendre l'attaquant ou
//!   s'interposer (masque `targets`) ;
//! - une pièce clouée ne peut se déplacer que le long de la ligne qui la relie
//!   à son roi ;
//! - le roi ne va que sur des cases non attaquées, calculées en l'ôtant de
//!   l'échiquier : sinon il pourrait « fuir » le long du rayon d'une pièce
//!   glissante en se masquant lui-même.
//!
//! La prise en passant, rare mais piégeuse (elle retire deux pions d'une même
//! rangée et peut ainsi découvrir le roi), est validée en simulant le coup.
//!
//! La recherche de quiescence n'examine, hors échec, que les coups tactiques
//! (prises et promotions en dame) : `generate_tactical_moves` ne produit
//! qu'eux, sans perdre de temps sur les coups tranquilles, et
//! `has_legal_moves` dit s'il reste un coup quand il n'y a rien à prendre
//! (pour reconnaître le pat).

use crate::attacks::{
    between, bishop_attacks, king_attacks, knight_attacks, line, pawn_attacks, rook_attacks,
};
use crate::bitboard::{
    lsb, more_than_one, squares, Bitboard, FILE_A, FILE_H, RANK_1, RANK_4, RANK_5, RANK_8,
};
use crate::board::Board;
use crate::moves::{Move, MoveList};
use crate::types::{Color, PieceType, Square, CASTLING_MOVES};

/// Ajoute à `list` tous les coups légaux de la position.
pub fn generate_legal_moves(board: &Board, list: &mut MoveList) {
    generate::<false>(board, list);
}

/// Ajoute à `list` les coups légaux tactiques de la position : toutes les
/// prises (prise en passant et promotions avec prise comprises) et les
/// promotions en dame sans prise. Ce sont exactement les coups légaux que
/// retient [`crate::search::ordering::is_tactical`], et dans l'ordre où
/// `generate_legal_moves` les produit : la recherche de quiescence, qui les
/// trie à note égale dans l'ordre de la génération, les examine donc dans le
/// même ordre qu'en filtrant la liste complète.
pub fn generate_tactical_moves(board: &Board, list: &mut MoveList) {
    generate::<true>(board, list);
}

/// Dit si la position a au moins un coup légal, sans forcément tous les
/// générer : un déplacement du roi ou une avance d'un pion non cloué suffit
/// le plus souvent à répondre.
pub fn has_legal_moves(board: &Board) -> bool {
    let us = board.side_to_move();
    let them = !us;
    let ours = board.colors(us);
    let occupied = board.occupied();
    let king = board.king_square(us);
    let without_king = occupied ^ king.bb();
    if squares(king_attacks(king) & !ours).any(|to| !board.is_attacked_by(to, them, without_king)) {
        return true;
    }
    // Hors échec, l'avance d'un pion qui n'est pas cloué est toujours légale.
    if board.checkers() == 0 {
        let theirs = board.colors(them);
        let pinned = pinned_pieces(board, king, ours, theirs, occupied);
        let pawns = board.colored_pieces(us, PieceType::Pawn) & !pinned;
        let up = match us {
            Color::White => 8,
            Color::Black => -8,
        };
        if shift(pawns, up) & !occupied != 0 {
            return true;
        }
    }
    let mut list = MoveList::new();
    generate::<false>(board, &mut list);
    !list.is_empty()
}

/// Génération commune : tous les coups légaux, ou seulement les coups
/// tactiques si `TACTICAL` (voir `generate_tactical_moves`).
#[inline(always)]
fn generate<const TACTICAL: bool>(board: &Board, list: &mut MoveList) {
    let us = board.side_to_move();
    let them = !us;
    let ours = board.colors(us);
    let theirs = board.colors(them);
    let occupied = ours | theirs;
    let king = board.king_square(us);
    let checkers = board.attackers_to(king, occupied) & theirs;

    // Le roi, vers les cases que l'adversaire n'attaque pas.
    let without_king = occupied ^ king.bb();
    let king_targets = if TACTICAL { theirs } else { !ours };
    for to in squares(king_attacks(king) & king_targets) {
        if !board.is_attacked_by(to, them, without_king) {
            let kind = if theirs & to.bb() != 0 {
                Move::CAPTURE
            } else {
                Move::QUIET
            };
            list.push(Move::new(king, to, kind));
        }
    }

    // En double échec, seul le roi peut bouger.
    if more_than_one(checkers) {
        return;
    }

    // Destinations permises aux autres pièces : toute case sans pièce à nous,
    // ou, en échec, la pièce qui donne échec et les cases qui la séparent du roi.
    let targets = if checkers == 0 {
        !ours
    } else {
        checkers | between(king, lsb(checkers))
    };
    let pinned = pinned_pieces(board, king, ours, theirs, occupied);
    // Les pièces autres que les pions ne font de coup tactique qu'en prenant.
    let piece_targets = if TACTICAL { targets & theirs } else { targets };

    // Cavaliers : cloué, un cavalier ne peut jamais bouger.
    for from in squares(board.colored_pieces(us, PieceType::Knight) & !pinned) {
        push_moves(list, from, knight_attacks(from) & piece_targets, theirs);
    }

    // Fous, tours et dames (une dame est traitée comme un fou puis comme une tour).
    let queens = board.colored_pieces(us, PieceType::Queen);
    for from in squares(board.colored_pieces(us, PieceType::Bishop) | queens) {
        let mut destinations = bishop_attacks(from, occupied) & piece_targets;
        if pinned & from.bb() != 0 {
            destinations &= line(king, from);
        }
        push_moves(list, from, destinations, theirs);
    }
    for from in squares(board.colored_pieces(us, PieceType::Rook) | queens) {
        let mut destinations = rook_attacks(from, occupied) & piece_targets;
        if pinned & from.bb() != 0 {
            destinations &= line(king, from);
        }
        push_moves(list, from, destinations, theirs);
    }

    generate_pawn_moves::<TACTICAL>(board, list, king, targets, pinned);

    if !TACTICAL && checkers == 0 {
        generate_castling(board, list, occupied);
    }
}

/// Liste des coups légaux de la position.
pub fn legal_moves(board: &Board) -> MoveList {
    let mut list = MoveList::new();
    generate_legal_moves(board, &mut list);
    list
}

// Raccourcis exposés directement sur le plateau.
impl Board {
    /// Liste des coups légaux de la position.
    pub fn legal_moves(&self) -> MoveList {
        legal_moves(self)
    }

    /// Coup légal correspondant à la notation UCI `text` (`e2e4`, `e7e8q`,
    /// `e1g1`…), s'il existe.
    pub fn parse_uci_move(&self, text: &str) -> Option<Move> {
        let text = text.trim().to_ascii_lowercase();
        self.legal_moves()
            .iter()
            .copied()
            .find(|mv| mv.to_string() == text)
    }
}

/// Ajoute les coups de `from` vers chaque case de `destinations`.
#[inline]
fn push_moves(list: &mut MoveList, from: Square, destinations: Bitboard, theirs: Bitboard) {
    for to in squares(destinations & theirs) {
        list.push(Move::new(from, to, Move::CAPTURE));
    }
    for to in squares(destinations & !theirs) {
        list.push(Move::new(from, to, Move::QUIET));
    }
}

/// Nos pièces clouées : seules entre notre roi et une pièce glissante adverse
/// alignée avec lui.
fn pinned_pieces(
    board: &Board,
    king: Square,
    ours: Bitboard,
    theirs: Bitboard,
    occupied: Bitboard,
) -> Bitboard {
    let them = !board.side_to_move();
    let queens = board.colored_pieces(them, PieceType::Queen);
    // Pièces glissantes adverses qui verraient notre roi si nos propres pièces
    // étaient transparentes.
    let snipers = (rook_attacks(king, theirs)
        & (board.colored_pieces(them, PieceType::Rook) | queens))
        | (bishop_attacks(king, theirs) & (board.colored_pieces(them, PieceType::Bishop) | queens));
    let mut pinned = 0;
    for sniper in squares(snipers) {
        let blockers = between(king, sniper) & occupied;
        if blockers != 0 && !more_than_one(blockers) {
            pinned |= blockers;
        }
    }
    pinned & ours
}

/// Coups de pion : avances, prises, promotions et prise en passant (si
/// `TACTICAL`, seulement les prises et les promotions en dame).
#[inline(always)]
fn generate_pawn_moves<const TACTICAL: bool>(
    board: &Board,
    list: &mut MoveList,
    king: Square,
    targets: Bitboard,
    pinned: Bitboard,
) {
    let us = board.side_to_move();
    let pawns = board.colored_pieces(us, PieceType::Pawn);

    // Pions libres : tous ensemble, par décalage de bitboards.
    pawn_moves_from_set::<TACTICAL>(board, list, pawns & !pinned, targets);
    // Pions cloués : un par un, sans quitter la ligne du clouage.
    for from in squares(pawns & pinned) {
        pawn_moves_from_set::<TACTICAL>(board, list, from.bb(), targets & line(king, from));
    }

    // Prise en passant : on simule le coup et on vérifie qu'aucune pièce
    // adverse n'attaque ensuite notre roi. Ce test couvre à lui seul les
    // clouages (y compris sur la rangée) et les échecs, même celui donné par
    // le pion qui vient d'avancer.
    if let Some(ep) = board.ep_square() {
        let them = !us;
        let victim = match us {
            Color::White => ep.offset(-8),
            Color::Black => ep.offset(8),
        };
        let theirs_after = board.colors(them) ^ victim.bb();
        for from in squares(pawn_attacks(them, ep) & pawns) {
            let occupied_after = (board.occupied() ^ from.bb() ^ victim.bb()) | ep.bb();
            if board.attackers_to(king, occupied_after) & theirs_after == 0 {
                list.push(Move::new(from, ep, Move::EN_PASSANT));
            }
        }
    }
}

/// Avances, prises et promotions des pions de `pawns`, vers les cases de
/// `targets` (si `TACTICAL`, seulement les prises et les promotions en dame).
#[inline(always)]
fn pawn_moves_from_set<const TACTICAL: bool>(
    board: &Board,
    list: &mut MoveList,
    pawns: Bitboard,
    targets: Bitboard,
) {
    if pawns == 0 {
        return;
    }
    let us = board.side_to_move();
    let theirs = board.colors(!us);
    let empty = !board.occupied();

    // Décalages (en index de case) vers l'avant, et en diagonale vers les
    // colonnes a (« ouest ») et h (« est »).
    let (up, up_west, up_east, double_push_rank, promotion_rank) = match us {
        Color::White => (8, 7, 9, RANK_4, RANK_8),
        Color::Black => (-8, -9, -7, RANK_5, RANK_1),
    };

    let single = shift(pawns, up) & empty;
    let west = shift(pawns & !FILE_A, up_west) & theirs & targets;
    let east = shift(pawns & !FILE_H, up_east) & theirs & targets;

    if !TACTICAL {
        // L'avance double passe par une case vide (`single`) avant de compter la cible.
        let double = shift(single, up) & empty & double_push_rank & targets;
        for to in squares(single & targets & !promotion_rank) {
            list.push(Move::new(to.offset(-up), to, Move::QUIET));
        }
        for to in squares(double) {
            list.push(Move::new(to.offset(-2 * up), to, Move::DOUBLE_PUSH));
        }
    }
    for to in squares(west & !promotion_rank) {
        list.push(Move::new(to.offset(-up_west), to, Move::CAPTURE));
    }
    for to in squares(east & !promotion_rank) {
        list.push(Move::new(to.offset(-up_east), to, Move::CAPTURE));
    }
    for to in squares(single & targets & promotion_rank) {
        if TACTICAL {
            list.push(Move::new_promotion(
                to.offset(-up),
                to,
                PieceType::Queen,
                false,
            ));
        } else {
            push_promotions(list, to.offset(-up), to, false);
        }
    }
    for to in squares(west & promotion_rank) {
        push_promotions(list, to.offset(-up_west), to, true);
    }
    for to in squares(east & promotion_rank) {
        push_promotions(list, to.offset(-up_east), to, true);
    }
}

/// Décale tous les bits de `delta` cases (vers la 8ᵉ rangée si `delta` > 0).
#[inline]
fn shift(bb: Bitboard, delta: i8) -> Bitboard {
    if delta >= 0 {
        bb << delta
    } else {
        bb >> -delta
    }
}

/// Ajoute les quatre promotions possibles (dame, tour, fou, cavalier).
#[inline]
fn push_promotions(list: &mut MoveList, from: Square, to: Square, capture: bool) {
    for piece in PieceType::PROMOTIONS {
        list.push(Move::new_promotion(from, to, piece, capture));
    }
}

/// Roques. N'est appelée que si le camp au trait n'est pas en échec.
fn generate_castling(board: &Board, list: &mut MoveList, occupied: Bitboard) {
    let us = board.side_to_move();
    let them = !us;
    for castling in &CASTLING_MOVES[us.index()] {
        if board.castling_rights().contains(castling.right)
            && occupied & castling.empty == 0
            && squares(castling.safe).all(|sq| !board.is_attacked_by(sq, them, occupied))
        {
            let kind = if castling.kingside {
                Move::KING_CASTLE
            } else {
                Move::QUEEN_CASTLE
            };
            list.push(Move::new(castling.king_from, castling.king_to, kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Coups légaux d'une position, en notation UCI, triés.
    fn moves_of(fen: &str) -> Vec<String> {
        let board = Board::from_fen(fen).unwrap();
        let mut moves: Vec<String> = board.legal_moves().iter().map(Move::to_string).collect();
        moves.sort();
        moves
    }

    #[test]
    fn startpos_has_twenty_moves() {
        assert_eq!(Board::startpos().legal_moves().len(), 20);
    }

    #[test]
    fn en_passant_that_exposes_the_king_on_its_rank_is_illegal() {
        // bxc6 e.p. ôterait b5 et c5 de la 5ᵉ rangée : la tour h5 prendrait le roi a5.
        let moves = moves_of("8/8/8/KPp4r/8/8/8/7k w - c6 0 1");
        assert_eq!(moves, ["a5a4", "a5a6", "a5b6", "b5b6"]);
    }

    #[test]
    fn en_passant_can_capture_the_checking_pawn() {
        // Le pion d4 vient d'avancer de deux cases et donne échec au roi c5 :
        // exd3 e.p. le supprime.
        let moves = moves_of("8/8/8/2k5/3Pp3/8/8/4K3 b - d3 0 1");
        assert!(moves.contains(&"e4d3".to_string()));
    }

    #[test]
    fn castling_through_an_attacked_square_is_illegal() {
        // La tour f8 attaque f1 : pas de petit roque, mais le grand reste permis.
        let moves = moves_of("4kr2/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(!moves.contains(&"e1g1".to_string()));
        assert!(moves.contains(&"e1c1".to_string()));
        // b1 attaquée n'empêche pas le grand roque : le roi ne passe pas par b1.
        let moves = moves_of("1r2k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(moves.contains(&"e1c1".to_string()));
        assert!(moves.contains(&"e1g1".to_string()));
        // Pas de roque en échec.
        let moves = moves_of("4r1k1/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(!moves.contains(&"e1g1".to_string()));
        assert!(!moves.contains(&"e1c1".to_string()));
    }

    #[test]
    fn double_check_allows_only_king_moves() {
        // La tour e8 et le fou b4 donnent échec au roi e1 : le cavalier g3 ne peut rien.
        let board = Board::from_fen("4r1k1/8/8/8/1b6/6N1/8/4K3 w - - 0 1").unwrap();
        assert_eq!(board.checkers().count_ones(), 2);
        let moves = board.legal_moves();
        assert!(moves.iter().all(|mv| mv.from() == Square::E1));
        assert_eq!(moves.len(), 3); // d1, f1, f2
    }

    #[test]
    fn pinned_pieces_stay_on_the_pin_line() {
        // Le fou d2 est cloué par le fou b4 sur la diagonale b4-e1 : il ne peut
        // que prendre en b4 ou aller en c3.
        let moves = moves_of("4k3/8/8/8/1b6/8/3B4/4K3 w - - 0 1");
        let bishop_moves: Vec<&String> = moves.iter().filter(|m| m.starts_with("d2")).collect();
        assert_eq!(bishop_moves, ["d2b4", "d2c3"]);
    }

    #[test]
    fn checkmate_and_stalemate_have_no_moves() {
        // Mat du lion : 1. f3 e5 2. g4 Dh4#.
        let mate = Board::from_fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3")
            .unwrap();
        assert!(mate.in_check());
        assert!(mate.legal_moves().is_empty());
        // Pat : le roi a8 n'a aucune case.
        let stalemate = Board::from_fen("k7/8/1Q6/8/8/8/8/7K b - - 0 1").unwrap();
        assert!(!stalemate.in_check());
        assert!(stalemate.legal_moves().is_empty());
    }

    #[test]
    fn promotions_offer_four_pieces() {
        let moves = moves_of("8/P7/8/8/8/8/8/k6K w - - 0 1");
        let promotions: Vec<&String> = moves.iter().filter(|m| m.starts_with("a7a8")).collect();
        assert_eq!(promotions, ["a7a8b", "a7a8n", "a7a8q", "a7a8r"]);
    }

    /// Positions variées : celles des perft de référence, et les positions
    /// de parties jouées au hasard à partir de chacune.
    fn sample_positions() -> Vec<Board> {
        let mut rng = crate::rng::Rng::new(1);
        let mut positions = Vec::new();
        for reference in crate::perft::REFERENCE_POSITIONS {
            for _ in 0..40 {
                let mut board = Board::from_fen(reference.fen).unwrap();
                for _ in 0..rng.below(120) {
                    let moves = board.legal_moves();
                    if moves.is_empty() {
                        break;
                    }
                    board.make_move(moves[rng.below(moves.len())]);
                    positions.push(board.clone());
                }
            }
        }
        positions
    }

    #[test]
    fn tactical_moves_are_the_tactical_legal_moves_in_the_same_order() {
        use crate::search::ordering::is_tactical;
        let positions = sample_positions();
        assert!(positions.len() > 10_000);
        let (mut checks, mut promotions, mut en_passant) = (0, 0, 0);
        for board in &positions {
            let expected: Vec<Move> = board
                .legal_moves()
                .iter()
                .copied()
                .filter(|&mv| is_tactical(mv))
                .collect();
            let mut list = MoveList::new();
            generate_tactical_moves(board, &mut list);
            assert_eq!(
                list.iter().copied().collect::<Vec<_>>(),
                expected,
                "{board:?}"
            );
            checks += usize::from(board.in_check());
            promotions += usize::from(expected.iter().any(|mv| mv.promotion().is_some()));
            en_passant += usize::from(expected.iter().any(|mv| mv.is_en_passant()));
        }
        // L'échantillon couvre les cas particuliers.
        assert!(checks > 100 && promotions > 100 && en_passant > 10);
    }

    #[test]
    fn has_legal_moves_agrees_with_the_generator() {
        let mut positions = sample_positions();
        for fen in [
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            "k7/8/1Q6/8/8/8/8/7K b - - 0 1",
            // Pat avec un pion bloqué et un pion cloué.
            "8/8/8/8/8/1p6/1P6/k1K5 b - - 0 1",
            "8/8/8/8/k7/p7/P7/K1q5 w - - 0 1",
        ] {
            positions.push(Board::from_fen(fen).unwrap());
        }
        let mut without_moves = 0;
        for board in &positions {
            let expected = !board.legal_moves().is_empty();
            assert_eq!(has_legal_moves(board), expected, "{board:?}");
            without_moves += usize::from(!expected);
        }
        assert!(without_moves >= 2);
    }

    #[test]
    fn uci_moves_are_parsed_against_legal_moves() {
        let board = Board::startpos();
        assert!(board.parse_uci_move("e2e4").unwrap().is_double_push());
        assert!(board.parse_uci_move("G1F3").is_some());
        assert!(board.parse_uci_move("e2e5").is_none());
        assert!(board.parse_uci_move("e7e5").is_none());
        assert!(board.parse_uci_move("xyz").is_none());
    }
}
