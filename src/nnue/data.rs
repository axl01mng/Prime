//! Positions d'entraînement du réseau.
//!
//! Chaque position est enregistrée sur 32 octets : l'occupation de
//! l'échiquier (64 bits), puis la pièce de chaque case occupée (4 bits chacune,
//! dans l'ordre des cases), le score de la recherche du point de vue des
//! blancs, le résultat de la partie et le camp au trait. Les roques, la prise
//! en passant et les compteurs de coups ne sont pas gardés : le réseau ne les
//! voit pas.
//!
//! | octets | contenu                                                        |
//! |--------|----------------------------------------------------------------|
//! | 0–7    | cases occupées (bitboard, petit-boutiste)                       |
//! | 8–23   | pièces : couleur × 8 + type, 4 bits par case occupée, a1 d'abord |
//! | 24–25  | score des blancs en centipions (`i16`, petit-boutiste)          |
//! | 26     | résultat : 0 les noirs gagnent, 1 nulle, 2 les blancs gagnent  |
//! | 27     | camp au trait : 0 les blancs, 1 les noirs                       |
//! | 28–31  | réservés (nuls)                                                 |

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::bitboard::squares;
use crate::board::Board;
use crate::types::{Color, Piece, PieceType, Square};

/// Taille d'une position enregistrée.
pub const RECORD_LEN: usize = 32;

/// Résultat d'une partie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    BlackWins,
    Draw,
    WhiteWins,
}

impl Outcome {
    /// Victoire du camp `color`.
    pub fn win_for(color: Color) -> Outcome {
        match color {
            Color::White => Outcome::WhiteWins,
            Color::Black => Outcome::BlackWins,
        }
    }

    /// Points marqués par le camp `color` : 1, ½ ou 0.
    pub fn points_for(self, color: Color) -> f32 {
        let white = match self {
            Outcome::BlackWins => 0.0,
            Outcome::Draw => 0.5,
            Outcome::WhiteWins => 1.0,
        };
        match color {
            Color::White => white,
            Color::Black => 1.0 - white,
        }
    }

    fn to_byte(self) -> u8 {
        match self {
            Outcome::BlackWins => 0,
            Outcome::Draw => 1,
            Outcome::WhiteWins => 2,
        }
    }

    fn from_byte(byte: u8) -> Option<Outcome> {
        match byte {
            0 => Some(Outcome::BlackWins),
            1 => Some(Outcome::Draw),
            2 => Some(Outcome::WhiteWins),
            _ => None,
        }
    }
}

/// Une position enregistrée invalide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidRecord {
    /// Rang de la position dans le fichier (0 pour la première).
    pub index: usize,
}

impl fmt::Display for InvalidRecord {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "invalid training position #{}", self.index)
    }
}

impl std::error::Error for InvalidRecord {}

/// Position d'entraînement : pièces, score de la recherche, résultat de la
/// partie et camp au trait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    occupied: u64,
    pieces: [u8; 16],
    score: i16,
    outcome: Outcome,
    side_to_move: Color,
}

impl Record {
    /// Position `board`, de score `score` (centipions, du point de vue des
    /// blancs), tirée d'une partie terminée par `outcome`.
    pub fn new(board: &Board, score: i16, outcome: Outcome) -> Record {
        let occupied = board.occupied();
        let mut pieces = [0u8; 16];
        for (i, sq) in squares(occupied).enumerate() {
            let piece = board.piece_on(sq).expect("case occupée");
            let code = (piece.color.index() * 8 + piece.kind.index()) as u8;
            pieces[i / 2] |= code << (4 * (i % 2));
        }
        Record {
            occupied,
            pieces,
            score,
            outcome,
            side_to_move: board.side_to_move(),
        }
    }

    /// Score de la recherche, en centipions, du point de vue des blancs.
    pub fn score(&self) -> i16 {
        self.score
    }

    /// Résultat de la partie.
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// Le même enregistrement, avec un autre résultat.
    pub fn with_outcome(self, outcome: Outcome) -> Record {
        Record { outcome, ..self }
    }

    pub fn side_to_move(&self) -> Color {
        self.side_to_move
    }

    /// Les pièces et leurs cases, de a1 à h8.
    pub fn pieces(&self) -> impl Iterator<Item = (Piece, Square)> + '_ {
        squares(self.occupied).enumerate().map(|(i, sq)| {
            let code = (self.pieces[i / 2] >> (4 * (i % 2))) & 15;
            (decode_piece(code).expect("pièce vérifiée"), sq)
        })
    }

    /// Les 32 octets de l'enregistrement.
    pub fn to_bytes(&self) -> [u8; RECORD_LEN] {
        let mut bytes = [0u8; RECORD_LEN];
        bytes[..8].copy_from_slice(&self.occupied.to_le_bytes());
        bytes[8..24].copy_from_slice(&self.pieces);
        bytes[24..26].copy_from_slice(&self.score.to_le_bytes());
        bytes[26] = self.outcome.to_byte();
        bytes[27] = self.side_to_move.index() as u8;
        bytes
    }

    /// Relit un enregistrement ; `None` s'il est invalide (plus de 32
    /// pièces, code de pièce, résultat ou trait inconnus, octets réservés non
    /// nuls).
    pub fn from_bytes(bytes: &[u8; RECORD_LEN]) -> Option<Record> {
        let occupied = u64::from_le_bytes(bytes[..8].try_into().expect("8 octets"));
        let count = occupied.count_ones() as usize;
        if count > 32 || bytes[28..].iter().any(|&b| b != 0) {
            return None;
        }
        let pieces: [u8; 16] = bytes[8..24].try_into().expect("16 octets");
        for i in 0..32 {
            let code = (pieces[i / 2] >> (4 * (i % 2))) & 15;
            let valid = if i < count {
                decode_piece(code).is_some()
            } else {
                code == 0
            };
            if !valid {
                return None;
            }
        }
        let side_to_move = match bytes[27] {
            0 => Color::White,
            1 => Color::Black,
            _ => return None,
        };
        Some(Record {
            occupied,
            pieces,
            score: i16::from_le_bytes([bytes[24], bytes[25]]),
            outcome: Outcome::from_byte(bytes[26])?,
            side_to_move,
        })
    }
}

/// Pièce de code `couleur × 8 + type`.
fn decode_piece(code: u8) -> Option<Piece> {
    let color = if code & 8 == 0 {
        Color::White
    } else {
        Color::Black
    };
    let kind = *PieceType::ALL.get((code & 7) as usize)?;
    Some(Piece::new(color, kind))
}

/// Lit un fichier de positions d'entraînement.
pub fn read_records(path: &Path) -> io::Result<Vec<Record>> {
    let bytes = fs::read(path)?;
    if bytes.len() % RECORD_LEN != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{}: size is not a multiple of {RECORD_LEN} bytes",
                path.display()
            ),
        ));
    }
    bytes
        .chunks_exact(RECORD_LEN)
        .enumerate()
        .map(|(index, chunk)| {
            Record::from_bytes(chunk.try_into().expect("32 octets"))
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, InvalidRecord { index }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perft::REFERENCE_POSITIONS;

    #[test]
    fn records_keep_pieces_score_outcome_and_side() {
        for position in REFERENCE_POSITIONS {
            let board = Board::from_fen(position.fen).unwrap();
            let record = Record::new(&board, -123, Outcome::Draw);
            let again = Record::from_bytes(&record.to_bytes()).unwrap();
            assert_eq!(again, record);
            assert_eq!(again.score(), -123);
            assert_eq!(again.outcome(), Outcome::Draw);
            assert_eq!(again.side_to_move(), board.side_to_move());
            let pieces: Vec<(Piece, Square)> = again.pieces().collect();
            assert_eq!(pieces.len(), board.occupied().count_ones() as usize);
            for (piece, sq) in pieces {
                assert_eq!(board.piece_on(sq), Some(piece), "{}", position.name);
            }
        }
        let record = Record::new(&Board::startpos(), 0, Outcome::Draw);
        assert_eq!(
            record.with_outcome(Outcome::WhiteWins).outcome(),
            Outcome::WhiteWins
        );
    }

    #[test]
    fn invalid_records_are_rejected() {
        let good = Record::new(&Board::startpos(), 15, Outcome::WhiteWins).to_bytes();
        assert!(Record::from_bytes(&good).is_some());
        let mut bad_outcome = good;
        bad_outcome[26] = 3;
        let mut bad_side = good;
        bad_side[27] = 2;
        let mut bad_piece = good;
        bad_piece[8] = 0x06; // type 6 : aucune pièce
        let mut reserved = good;
        reserved[31] = 1;
        for bad in [bad_outcome, bad_side, bad_piece, reserved] {
            assert!(Record::from_bytes(&bad).is_none());
        }
        // Deux rois : seuls les deux premiers codes servent, les suivants
        // doivent rester nuls.
        let kings = Board::from_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let mut extra_piece = Record::new(&kings, 0, Outcome::Draw).to_bytes();
        assert!(Record::from_bytes(&extra_piece).is_some());
        extra_piece[9] = 0x01;
        assert!(Record::from_bytes(&extra_piece).is_none());
    }

    #[test]
    fn outcomes_give_points_to_each_side() {
        assert_eq!(Outcome::WhiteWins.points_for(Color::White), 1.0);
        assert_eq!(Outcome::WhiteWins.points_for(Color::Black), 0.0);
        assert_eq!(Outcome::Draw.points_for(Color::Black), 0.5);
        assert_eq!(Outcome::win_for(Color::Black), Outcome::BlackWins);
        assert_eq!(Outcome::BlackWins.points_for(Color::Black), 1.0);
    }

    #[test]
    fn files_of_records_are_read_back() {
        let dir = std::env::temp_dir().join(format!("prime-data-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("records.bin");
        let records: Vec<Record> = REFERENCE_POSITIONS
            .iter()
            .map(|p| Record::new(&Board::from_fen(p.fen).unwrap(), 7, Outcome::BlackWins))
            .collect();
        let bytes: Vec<u8> = records.iter().flat_map(|r| r.to_bytes()).collect();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(read_records(&path).unwrap(), records);
        fs::write(&path, &bytes[..40]).unwrap();
        assert!(read_records(&path).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
