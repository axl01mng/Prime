//! Format Polyglot des livres d'ouvertures (fichiers `.bin`), que lisent la
//! plupart des interfaces et des moteurs.
//!
//! Un livre est une suite d'entrées de 16 octets, triées par clé ; les
//! entiers sont gros-boutistes :
//!
//! | octets | champ |
//! |--------|-------|
//! | 0 à 7  | clé de la position |
//! | 8 et 9 | coup |
//! | 10 et 11 | poids : plus il est grand, plus le coup est joué |
//! | 12 à 15 | apprentissage (inutilisé) |
//!
//! La clé est un hachage de Zobrist à nombres fixés une fois pour toutes
//! ([`RANDOM64`]) : tous les programmes calculent la même clé pour la même
//! position. Un coup tient sur 16 bits : case d'arrivée (bits 0 à 5), case
//! de départ (bits 6 à 11), promotion (bits 12 à 14 : 1 cavalier, 2 fou,
//! 3 tour, 4 dame). Le roque s'écrit comme la prise de sa propre tour par le
//! roi : `e1h1`, `e1a1`, `e8h8`, `e8a8`.

use super::random::RANDOM64;
use crate::attacks::pawn_attacks;
use crate::board::Board;
use crate::moves::Move;
use crate::types::{CastlingRights, Color, PieceType, Square};

/// Taille d'une entrée, en octets.
pub const ENTRY_SIZE: usize = 16;

/// Une entrée du livre : un coup d'une position, et son poids.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: u64,
    pub mv: u16,
    pub weight: u16,
    pub learn: u32,
}

/// Clé Polyglot de `board`.
pub fn key(board: &Board) -> u64 {
    let mut key = 0;
    for sq in Square::all() {
        if let Some(piece) = board.piece_on(sq) {
            // Pion noir 0, pion blanc 1, cavalier noir 2… roi blanc 11.
            let kind = 2 * piece.kind.index() + usize::from(piece.color == Color::White);
            key ^= RANDOM64[64 * kind + sq.index()];
        }
    }
    let rights = [
        CastlingRights::WHITE_KINGSIDE,
        CastlingRights::WHITE_QUEENSIDE,
        CastlingRights::BLACK_KINGSIDE,
        CastlingRights::BLACK_QUEENSIDE,
    ];
    for (i, right) in rights.into_iter().enumerate() {
        if board.castling_rights().contains(right) {
            key ^= RANDOM64[768 + i];
        }
    }
    // La prise en passant ne compte que si un pion du camp au trait se
    // trouve à côté du pion qui vient d'avancer de deux cases.
    if let Some(ep) = board.ep_square() {
        let us = board.side_to_move();
        if pawn_attacks(!us, ep) & board.colored_pieces(us, PieceType::Pawn) != 0 {
            key ^= RANDOM64[772 + ep.file() as usize];
        }
    }
    if board.side_to_move() == Color::White {
        key ^= RANDOM64[780];
    }
    key
}

/// Coup Polyglot de `mv`.
pub fn encode_move(mv: Move) -> u16 {
    let from = mv.from();
    let mut to = mv.to();
    if mv.is_castle() {
        // Le roi « prend » sa tour.
        let rook_file = if to.file() > from.file() { 7 } else { 0 };
        to = Square::from_coords(rook_file, from.rank());
    }
    let promotion = match mv.promotion() {
        Some(PieceType::Knight) => 1,
        Some(PieceType::Bishop) => 2,
        Some(PieceType::Rook) => 3,
        Some(PieceType::Queen) => 4,
        _ => 0,
    };
    to.index() as u16 | (from.index() as u16) << 6 | promotion << 12
}

/// Coup légal de `board` que désigne le coup Polyglot `raw`, ou `None`.
/// Un roque écrit comme un simple déplacement du roi (`e1g1`), comme le
/// font certains livres, est accepté aussi.
pub fn decode_move(board: &Board, raw: u16) -> Option<Move> {
    let legal = board.legal_moves();
    if let Some(&mv) = legal.iter().find(|&&mv| encode_move(mv) == raw) {
        return Some(mv);
    }
    let from = Square::new((raw >> 6 & 63) as u8);
    let to = Square::new((raw & 63) as u8);
    legal
        .iter()
        .copied()
        .find(|mv| mv.is_castle() && mv.from() == from && mv.to() == to)
}

/// Entrées d'un fichier Polyglot, vérifiées : une taille multiple de
/// 16 octets, des clés dans l'ordre.
pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    if bytes.len() % ENTRY_SIZE != 0 {
        return Err(format!(
            "{} bytes, not a multiple of {ENTRY_SIZE}: not a Polyglot book",
            bytes.len()
        ));
    }
    let entries: Vec<Entry> = bytes
        .chunks_exact(ENTRY_SIZE)
        .map(|chunk| {
            let mut key = [0; 8];
            key.copy_from_slice(&chunk[..8]);
            let mut learn = [0; 4];
            learn.copy_from_slice(&chunk[12..]);
            Entry {
                key: u64::from_be_bytes(key),
                mv: u16::from_be_bytes([chunk[8], chunk[9]]),
                weight: u16::from_be_bytes([chunk[10], chunk[11]]),
                learn: u32::from_be_bytes(learn),
            }
        })
        .collect();
    if entries.windows(2).any(|pair| pair[0].key > pair[1].key) {
        return Err("entries not sorted by key: not a Polyglot book".to_string());
    }
    Ok(entries)
}

/// Fichier Polyglot des entrées `entries`, déjà triées par clé.
pub fn write(entries: &[Entry]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(entries.len() * ENTRY_SIZE);
    for entry in entries {
        bytes.extend_from_slice(&entry.key.to_be_bytes());
        bytes.extend_from_slice(&entry.mv.to_be_bytes());
        bytes.extend_from_slice(&entry.weight.to_be_bytes());
        bytes.extend_from_slice(&entry.learn.to_be_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_after(moves: &str) -> Board {
        let mut board = Board::startpos();
        for text in moves.split_whitespace() {
            let mv = board.parse_uci_move(text).unwrap();
            board.make_move(mv);
        }
        board
    }

    /// Les clés données en exemple par la description du format.
    #[test]
    fn keys_of_the_reference_positions() {
        let cases = [
            ("", 0x463b96181691fc9c),
            ("e2e4", 0x823c9b50fd114196),
            ("e2e4 d7d5", 0x0756b94461c50fb0),
            ("e2e4 d7d5 e4e5", 0x662fafb965db29d4),
            ("e2e4 d7d5 e4e5 f7f5", 0x22a48b5a8e47ff78),
            ("e2e4 d7d5 e4e5 f7f5 e1e2", 0x652a607ca3f242c1),
            ("e2e4 d7d5 e4e5 f7f5 e1e2 e8f7", 0x00fdd303c946bdd9),
            ("a2a4 b7b5 h2h4 b5b4 c2c4", 0x3c8123ea7b067637),
            ("a2a4 b7b5 h2h4 b5b4 c2c4 b4c3 a1a3", 0x5c3f9b829b279560),
        ];
        for (moves, expected) in cases {
            assert_eq!(key(&board_after(moves)), expected, "{moves}");
        }
    }

    #[test]
    fn moves_round_trip() {
        let board = Board::from_fen("r3k2r/1P6/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        for &mv in board.legal_moves().iter() {
            assert_eq!(decode_move(&board, encode_move(mv)), Some(mv), "{mv}");
        }
        let castle = board.parse_uci_move("e1g1").unwrap();
        assert_eq!(encode_move(castle), 4 << 6 | 7); // e1h1
        let promotion = board.parse_uci_move("b7a8n").unwrap();
        assert_eq!(encode_move(promotion), 1 << 12 | 49 << 6 | 56); // b7a8, cavalier
                                                                    // Roque écrit comme un déplacement du roi.
        assert_eq!(decode_move(&board, 4 << 6 | 6), Some(castle));
        // Coup illégal.
        assert_eq!(decode_move(&board, 4 << 6 | 20), None);
    }

    #[test]
    fn files_round_trip() {
        let entries = [
            Entry {
                key: 1,
                mv: 0x031C,
                weight: 5,
                learn: 0,
            },
            Entry {
                key: 1,
                mv: 0x02DB,
                weight: 2,
                learn: 7,
            },
            Entry {
                key: 0xFEDC_BA98_7654_3210,
                mv: 1,
                weight: 65535,
                learn: 0,
            },
        ];
        let bytes = write(&entries);
        assert_eq!(bytes.len(), 48);
        assert_eq!(&bytes[..10], &[0, 0, 0, 0, 0, 0, 0, 1, 0x03, 0x1C]);
        assert_eq!(parse(&bytes).unwrap(), entries);
        assert!(parse(&bytes[..47]).is_err());
        let mut unsorted = entries;
        unsorted.swap(0, 2);
        assert!(parse(&write(&unsorted)).is_err());
    }
}
