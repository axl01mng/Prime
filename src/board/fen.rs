//! Lecture et écriture de positions au format FEN (Forsyth-Edwards Notation).

use std::fmt;

use super::Board;
use crate::attacks::pawn_attacks;
use crate::bitboard::{RANK_1, RANK_8};
use crate::types::{CastlingRights, Color, Piece, PieceType, Square, CASTLING_MOVES};

/// FEN de la position initiale.
pub const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Erreur de lecture d'une FEN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FenError {
    /// Champ obligatoire absent (placement des pièces ou trait).
    MissingField(&'static str),
    /// Plus de six champs.
    TooManyFields(usize),
    /// Placement des pièces mal formé.
    Placement(String),
    /// Trait autre que `w` ou `b`.
    SideToMove(String),
    /// Droits de roque mal formés.
    Castling(String),
    /// Case de prise en passant invalide ou incohérente avec la position.
    EnPassant(String),
    /// Compteur de demi-coups ou numéro de coup invalide.
    Counter(String),
    /// Position impossible : nombre de rois, pion sur la première ou la
    /// dernière rangée, camp qui n'a pas le trait en échec.
    IllegalPosition(String),
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FenError::MissingField(field) => write!(f, "invalid FEN: missing {field}"),
            FenError::TooManyFields(count) => {
                write!(f, "invalid FEN: expected at most 6 fields, found {count}")
            }
            FenError::Placement(reason) => write!(f, "invalid FEN piece placement: {reason}"),
            FenError::SideToMove(side) => {
                write!(f, "invalid FEN side to move '{side}' (expected 'w' or 'b')")
            }
            FenError::Castling(rights) => write!(f, "invalid FEN castling rights '{rights}'"),
            FenError::EnPassant(reason) => write!(f, "invalid FEN en passant square: {reason}"),
            FenError::Counter(counter) => write!(f, "invalid FEN move counter '{counter}'"),
            FenError::IllegalPosition(reason) => write!(f, "illegal position: {reason}"),
        }
    }
}

impl std::error::Error for FenError {}

impl Board {
    /// Lit une position FEN.
    ///
    /// Les champs « roques », « en passant » et les deux compteurs sont
    /// facultatifs (valeurs par défaut `-`, `-`, `0` et `1`), ce qui accepte
    /// aussi les positions EPD à 4 champs. Deux normalisations sont appliquées :
    /// - un droit de roque est ignoré si le roi ou la tour concernés ne sont
    ///   pas sur leur case initiale ;
    /// - la case de prise en passant est ignorée si aucun pion ne peut y prendre.
    pub fn from_fen(fen: &str) -> Result<Board, FenError> {
        let fields: Vec<&str> = fen.split_whitespace().collect();
        if fields.len() > 6 {
            return Err(FenError::TooManyFields(fields.len()));
        }
        let placement = fields
            .first()
            .copied()
            .ok_or(FenError::MissingField("piece placement"))?;
        let side = fields
            .get(1)
            .copied()
            .ok_or(FenError::MissingField("side to move"))?;
        let castling = fields.get(2).copied().unwrap_or("-");
        let en_passant = fields.get(3).copied().unwrap_or("-");
        let halfmove = fields.get(4).copied().unwrap_or("0");
        let fullmove = fields.get(5).copied().unwrap_or("1");

        let mut board = Board::empty();
        parse_placement(&mut board, placement)?;
        board.side_to_move = match side {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(FenError::SideToMove(side.to_string())),
        };
        validate_position(&board)?;
        board.castling = parse_castling(&board, castling)?;
        board.ep_square = parse_en_passant(&board, en_passant)?;
        board.halfmove_clock = halfmove
            .parse()
            .map_err(|_| FenError::Counter(halfmove.to_string()))?;
        let fullmove: u32 = fullmove
            .parse()
            .map_err(|_| FenError::Counter(fullmove.to_string()))?;
        board.fullmove_number = fullmove.max(1);
        board.hash = board.compute_hash();
        Ok(board)
    }

    /// Écrit la position au format FEN.
    pub fn to_fen(&self) -> String {
        let mut fen = String::with_capacity(90);
        for rank in (0..8).rev() {
            let mut empty = 0u8;
            for file in 0..8 {
                match self.piece_on(Square::from_coords(file, rank)) {
                    Some(piece) => {
                        if empty > 0 {
                            fen.push((b'0' + empty) as char);
                            empty = 0;
                        }
                        fen.push(piece.to_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                fen.push((b'0' + empty) as char);
            }
            if rank > 0 {
                fen.push('/');
            }
        }
        let side = match self.side_to_move {
            Color::White => 'w',
            Color::Black => 'b',
        };
        let ep = self
            .ep_square
            .map_or_else(|| "-".to_string(), |sq| sq.to_string());
        format!(
            "{fen} {side} {} {ep} {} {}",
            self.castling, self.halfmove_clock, self.fullmove_number
        )
    }
}

/// Lit le premier champ : les rangées de la 8ᵉ à la 1ʳᵉ, séparées par `/`.
fn parse_placement(board: &mut Board, placement: &str) -> Result<(), FenError> {
    let ranks: Vec<&str> = placement.split('/').collect();
    if ranks.len() != 8 {
        return Err(FenError::Placement(format!(
            "expected 8 ranks, found {}",
            ranks.len()
        )));
    }
    for (rank, text) in (0..8u8).rev().zip(ranks) {
        let mut file = 0u8;
        for c in text.chars() {
            if file >= 8 {
                return Err(FenError::Placement(format!(
                    "rank {} has more than 8 squares",
                    rank + 1
                )));
            }
            match c {
                '1'..='8' => file += c as u8 - b'0',
                _ => {
                    let piece = Piece::from_char(c)
                        .ok_or_else(|| FenError::Placement(format!("invalid character '{c}'")))?;
                    board.add_piece(piece, Square::from_coords(file, rank));
                    file += 1;
                }
            }
        }
        if file != 8 {
            return Err(FenError::Placement(format!(
                "rank {} has {file} squares instead of 8",
                rank + 1
            )));
        }
    }
    Ok(())
}

/// Vérifie que la position est jouable : un roi de chaque couleur, aucun pion
/// sur la première ou la dernière rangée, et pas d'échec au camp qui n'a pas
/// le trait (son roi pourrait être pris).
fn validate_position(board: &Board) -> Result<(), FenError> {
    for color in Color::ALL {
        let kings = board.colored_pieces(color, PieceType::King).count_ones();
        if kings != 1 {
            return Err(FenError::IllegalPosition(format!(
                "{color:?} has {kings} kings instead of 1"
            )));
        }
    }
    if board.pieces(PieceType::Pawn) & (RANK_1 | RANK_8) != 0 {
        return Err(FenError::IllegalPosition(
            "pawn on the first or last rank".to_string(),
        ));
    }
    let us = board.side_to_move;
    if board.is_attacked_by(board.king_square(!us), us, board.occupied()) {
        return Err(FenError::IllegalPosition(
            "the side not to move is in check".to_string(),
        ));
    }
    Ok(())
}

/// Lit les droits de roque, en ignorant ceux que la position rend impossibles.
fn parse_castling(board: &Board, text: &str) -> Result<CastlingRights, FenError> {
    let mut rights = CastlingRights::NONE;
    if text != "-" {
        for c in text.chars() {
            rights = rights
                | match c {
                    'K' => CastlingRights::WHITE_KINGSIDE,
                    'Q' => CastlingRights::WHITE_QUEENSIDE,
                    'k' => CastlingRights::BLACK_KINGSIDE,
                    'q' => CastlingRights::BLACK_QUEENSIDE,
                    _ => return Err(FenError::Castling(text.to_string())),
                };
        }
    }
    for color in Color::ALL {
        for castling in &CASTLING_MOVES[color.index()] {
            let king = Some(Piece::new(color, PieceType::King));
            let rook = Some(Piece::new(color, PieceType::Rook));
            if board.piece_on(castling.king_from) != king
                || board.piece_on(castling.rook_from) != rook
            {
                rights = rights.without(castling.right);
            }
        }
    }
    Ok(rights)
}

/// Lit la case de prise en passant et vérifie sa cohérence avec la position.
fn parse_en_passant(board: &Board, text: &str) -> Result<Option<Square>, FenError> {
    if text == "-" {
        return Ok(None);
    }
    let sq = Square::parse(text)
        .ok_or_else(|| FenError::EnPassant(format!("'{text}' is not a square")))?;
    let us = board.side_to_move;
    // Le pion adverse vient d'avancer de deux cases en passant par `sq`.
    let (expected_rank, forward): (u8, i8) = match us {
        Color::White => (5, 8),
        Color::Black => (2, -8),
    };
    if sq.rank() != expected_rank {
        return Err(FenError::EnPassant(format!(
            "{sq} is not on the expected rank"
        )));
    }
    let pushed_pawn = sq.offset(-forward);
    let origin = sq.offset(forward);
    if board.piece_on(pushed_pawn) != Some(Piece::new(!us, PieceType::Pawn))
        || board.piece_on(sq).is_some()
        || board.piece_on(origin).is_some()
    {
        return Err(FenError::EnPassant(format!(
            "{sq} is inconsistent with the position"
        )));
    }
    // Normalisation : la case n'est gardée que si l'un de nos pions peut y prendre.
    if pawn_attacks(!us, sq) & board.colored_pieces(us, PieceType::Pawn) == 0 {
        return Ok(None);
    }
    Ok(Some(sq))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for fen in [
            STARTPOS_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
            "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
            // Prise en passant possible : le pion e5 peut prendre en f6.
            "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
        ] {
            let board = Board::from_fen(fen).unwrap();
            assert_eq!(board.to_fen(), fen);
            assert_eq!(board.hash(), board.compute_hash());
        }
    }

    #[test]
    fn optional_fields_take_default_values() {
        let board = Board::from_fen("8/8/8/8/8/8/8/K6k w").unwrap();
        assert_eq!(board.to_fen(), "8/8/8/8/8/8/8/K6k w - - 0 1");
        let board =
            Board::from_fen("  rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR   w KQkq -  ").unwrap();
        assert_eq!(board.to_fen(), STARTPOS_FEN);
    }

    #[test]
    fn useless_en_passant_square_is_dropped() {
        // Après 1. e4, aucun pion noir ne peut prendre en e3.
        let board =
            Board::from_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1").unwrap();
        assert_eq!(board.ep_square(), None);
        assert_eq!(
            board.to_fen(),
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"
        );
    }

    #[test]
    fn impossible_castling_rights_are_dropped() {
        // Pas de tour en h1 : le droit K est ignoré.
        let board = Board::from_fen("r3k2r/8/8/8/8/8/8/R3K3 w KQkq - 0 1").unwrap();
        assert_eq!(board.castling_rights().to_string(), "Qkq");
    }

    #[test]
    fn invalid_fens_are_rejected() {
        for fen in [
            "",
            // 7 rangées seulement
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP w KQkq - 0 1",
            // rangée trop longue
            "rnbqkbnr/pppppppp/44p/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            // rangée trop courte
            "rnbqkbnr/pppppppp/7/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            // pièce inconnue
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNX w KQkq - 0 1",
            // trait invalide
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR x KQkq - 0 1",
            // roques invalides
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkx - 0 1",
            // case de prise en passant invalide
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e9 0 1",
            // prise en passant incohérente : aucun pion noir en e5
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e6 0 1",
            // compteurs invalides
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - x 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 -3",
            // trop de champs
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1 e2e4",
            // pas de roi blanc
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR w kq - 0 1",
            // pion sur la première rangée
            "4k3/8/8/8/8/8/8/4K2P w - - 0 1",
            // les noirs, qui n'ont pas le trait, sont en échec
            "4k3/8/8/8/8/8/8/4R1K1 w - - 0 1",
        ] {
            assert!(
                Board::from_fen(fen).is_err(),
                "FEN acceptée à tort : {fen:?}"
            );
        }
    }
}
