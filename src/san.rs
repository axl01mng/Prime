//! Notation algébrique abrégée (SAN) : `e4`, `Nf3`, `exd5`, `O-O`, `e8=Q+`…
//!
//! Avec les interfaces, Prime parle UCI (`e2e4`). La notation algébrique
//! sert au livre d'ouvertures intégré, écrit comme on écrit les parties, et
//! à l'affichage des variantes. Les lettres des pièces sont les lettres
//! anglaises : N (cavalier), B (fou), R (tour), Q (dame), K (roi).

use crate::board::Board;
use crate::moves::Move;
use crate::types::{PieceType, Square};

/// Coup légal de `board` noté `text` en notation algébrique. Les signes
/// d'échec (`+`, `#`) et les annotations (`!`, `?`) sont facultatifs, la
/// promotion s'écrit `e8=Q` ou `e8Q`, le roque `O-O` ou `0-0`.
pub fn parse(board: &Board, text: &str) -> Result<Move, String> {
    let san = text.trim_end_matches(['+', '#', '!', '?']);
    let legal = board.legal_moves();
    let found: Vec<Move> = match san {
        "O-O" | "0-0" | "O-O-O" | "0-0-0" => {
            let kingside = san.len() == 3;
            legal
                .iter()
                .copied()
                .filter(|mv| mv.is_castle() && (mv.to().file() > mv.from().file()) == kingside)
                .collect()
        }
        _ => {
            let pattern = Pattern::parse(san).ok_or_else(|| format!("invalid move '{text}'"))?;
            legal
                .iter()
                .copied()
                .filter(|&mv| pattern.matches(board, mv))
                .collect()
        }
    };
    match found.as_slice() {
        [mv] => Ok(*mv),
        [] => Err(format!("illegal move '{text}'")),
        _ => Err(format!("ambiguous move '{text}'")),
    }
}

/// Ce que dit un coup en notation algébrique (hors roque).
struct Pattern {
    piece: PieceType,
    to: Square,
    /// Colonne et rangée de départ, quand elles sont indiquées.
    from_file: Option<u8>,
    from_rank: Option<u8>,
    promotion: Option<PieceType>,
}

impl Pattern {
    fn parse(san: &str) -> Option<Pattern> {
        let (piece, rest) = match san.chars().next()? {
            c @ ('N' | 'B' | 'R' | 'Q' | 'K') => (PieceType::from_char(c)?, &san[1..]),
            _ => (PieceType::Pawn, san),
        };
        let mut chars: Vec<char> = rest.chars().filter(|&c| c != 'x').collect();
        let mut promotion = None;
        if let Some(&last) = chars.last() {
            if piece == PieceType::Pawn && matches!(last, 'N' | 'B' | 'R' | 'Q') {
                promotion = PieceType::from_char(last);
                chars.pop();
                if chars.last() == Some(&'=') {
                    chars.pop();
                }
            }
        }
        if chars.len() < 2 || chars.len() > 4 {
            return None;
        }
        let split = chars.len() - 2;
        let to: String = chars[split..].iter().collect();
        let to = Square::parse(&to)?;
        let (mut from_file, mut from_rank) = (None, None);
        for &c in &chars[..split] {
            match c {
                'a'..='h' if from_file.is_none() && from_rank.is_none() => {
                    from_file = Some(c as u8 - b'a');
                }
                '1'..='8' if from_rank.is_none() => from_rank = Some(c as u8 - b'1'),
                _ => return None,
            }
        }
        // Un coup de pion sans colonne de départ est une avance.
        if piece == PieceType::Pawn && from_file.is_none() {
            from_file = Some(to.file());
        }
        Some(Pattern {
            piece,
            to,
            from_file,
            from_rank,
            promotion,
        })
    }

    fn matches(&self, board: &Board, mv: Move) -> bool {
        !mv.is_castle()
            && mv.to() == self.to
            && mv.promotion() == self.promotion
            && board.piece_on(mv.from()).map(|piece| piece.kind) == Some(self.piece)
            && self.from_file.map_or(true, |file| mv.from().file() == file)
            && self.from_rank.map_or(true, |rank| mv.from().rank() == rank)
    }
}

/// `mv`, coup légal de `board`, en notation algébrique, avec `+` pour un
/// échec et `#` pour un mat.
pub fn format(board: &Board, mv: Move) -> String {
    let mut san = String::new();
    if mv.is_castle() {
        san.push_str(if mv.to().file() > mv.from().file() {
            "O-O"
        } else {
            "O-O-O"
        });
    } else {
        let piece = board
            .piece_on(mv.from())
            .map_or(PieceType::Pawn, |piece| piece.kind);
        if piece == PieceType::Pawn {
            if mv.is_capture() {
                san.push(file_char(mv.from()));
            }
        } else {
            san.push(piece.to_char().to_ascii_uppercase());
            // Une autre pièce de même sorte peut aller sur la même case : on
            // précise la colonne de départ, sinon la rangée, sinon les deux.
            let rivals: Vec<Square> = board
                .legal_moves()
                .iter()
                .filter(|other| {
                    other.to() == mv.to()
                        && other.from() != mv.from()
                        && !other.is_castle()
                        && board.piece_on(other.from()).map(|p| p.kind) == Some(piece)
                })
                .map(|other| other.from())
                .collect();
            if !rivals.is_empty() {
                let same_file = rivals.iter().any(|sq| sq.file() == mv.from().file());
                let same_rank = rivals.iter().any(|sq| sq.rank() == mv.from().rank());
                if !same_file {
                    san.push(file_char(mv.from()));
                } else if !same_rank {
                    san.push(rank_char(mv.from()));
                } else {
                    san.push(file_char(mv.from()));
                    san.push(rank_char(mv.from()));
                }
            }
        }
        if mv.is_capture() {
            san.push('x');
        }
        san.push_str(&mv.to().to_string());
        if let Some(promotion) = mv.promotion() {
            san.push('=');
            san.push(promotion.to_char().to_ascii_uppercase());
        }
    }
    let mut after = board.clone();
    after.make_move(mv);
    if after.in_check() {
        san.push(if after.legal_moves().is_empty() {
            '#'
        } else {
            '+'
        });
    }
    san
}

fn file_char(sq: Square) -> char {
    (b'a' + sq.file()) as char
}

fn rank_char(sq: Square) -> char {
    (b'1' + sq.rank()) as char
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque coup légal se relit tel qu'il s'écrit.
    fn round_trip(fen: &str) {
        let board = Board::from_fen(fen).unwrap();
        for &mv in board.legal_moves().iter() {
            let san = format(&board, mv);
            assert_eq!(parse(&board, &san), Ok(mv), "{fen} : {san}");
        }
    }

    #[test]
    fn every_legal_move_round_trips() {
        round_trip("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        // Roques, promotions, prises en passant, pièces à distinguer.
        round_trip("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        round_trip("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1");
        round_trip("n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1");
        round_trip("4k3/8/8/2pP4/8/8/8/4K3 w - c6 0 1");
        round_trip("7k/8/8/3Q4/8/3Q1Q2/8/K7 w - - 0 1");
    }

    #[test]
    fn writing() {
        let board = Board::from_fen("7k/8/8/3Q4/8/3Q1Q2/8/K7 w - - 0 1").unwrap();
        let san = |text: &str| format(&board, board.parse_uci_move(text).unwrap());
        assert_eq!(san("d3e4"), "Qd3e4"); // trois dames visent e4
        assert_eq!(san("d5d4"), "Q5d4+"); // échec par la grande diagonale
        assert_eq!(san("f3f8"), "Qf8#");
        let board = Board::startpos();
        assert_eq!(format(&board, board.parse_uci_move("g1f3").unwrap()), "Nf3");
    }

    #[test]
    fn reading() {
        let mut board = Board::startpos();
        for text in ["e4", "e5", "Nf3", "Nc6", "Bb5", "a6", "Bxc6", "dxc6", "O-O"] {
            let mv = parse(&board, text).unwrap();
            board.make_move(mv);
        }
        assert_eq!(
            board.to_fen(),
            "r1bqkbnr/1pp2ppp/p1p5/4p3/4P3/5N2/PPPP1PPP/RNBQ1RK1 b kq - 1 5"
        );
        let board = Board::from_fen("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        assert_eq!(parse(&board, "b8=Q+").unwrap().to_string(), "b7b8q");
        assert_eq!(parse(&board, "b8N").unwrap().to_string(), "b7b8n");
        assert_eq!(parse(&board, "0-0"), Err("illegal move '0-0'".to_string()));
        assert_eq!(parse(&board, "Kd9"), Err("invalid move 'Kd9'".to_string()));
        // Le pion doit dire sur quelle colonne il prend ; une dame de trop
        // rend le coup ambigu.
        let board = Board::from_fen("7k/8/8/3Q4/8/3Q1Q2/8/K7 w - - 0 1").unwrap();
        assert!(parse(&board, "Qe4").unwrap_err().starts_with("ambiguous"));
        assert_eq!(parse(&board, "Qd3e4").unwrap().to_string(), "d3e4");
    }
}
