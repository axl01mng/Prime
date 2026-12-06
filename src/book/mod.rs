//! Livres d'ouvertures : le livre intégré, et les livres au format Polyglot.
//!
//! Dans les premiers coups, la recherche ne vaut pas la théorie : des
//! générations de joueurs ont éprouvé les ouvertures bien au-delà de ce que
//! Prime voit en quelques secondes. Le livre intégré rassemble une
//! quarantaine de variantes classiques, des deux côtés, de dix à quinze coups
//! chacune ([`LINES`], dans `lines.txt`). Chaque coup y est joué en
//! proportion du nombre de variantes qui le jouent dans sa position : Prime
//! varie ses ouvertures d'une partie à l'autre. Les positions se
//! reconnaissent par leur clé, quel que soit l'ordre des coups qui y mène.
//!
//! Une variante marquée `[blancs]` ne sert qu'aux blancs : Prime sait y
//! répondre quand l'adversaire la choisit avec les noirs, mais ne la choisit
//! pas lui-même avec les noirs (de même pour `[noirs]`). C'est le cas des
//! défenses que Prime, à la vérification, juge nettement moins bonnes pour
//! le camp qui les choisit.
//!
//! Un livre au format Polyglot ([`polyglot`]), le format que lisent la
//! plupart des interfaces, peut remplacer le livre intégré ; le livre
//! intégré peut aussi s'écrire dans ce format ([`Book::to_polyglot`]).

pub mod polyglot;
mod random;

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use crate::board::Board;
use crate::moves::Move;
use crate::rng::Rng;
use crate::san;
use crate::types::Color;
use polyglot::Entry;

/// Les variantes du livre intégré : une par ligne, son nom (suivi de
/// `[blancs]` ou `[noirs]` si elle ne sert qu'à un camp), deux-points, puis
/// ses coups en notation algébrique ; `#` commence un commentaire.
pub const LINES: &str = include_str!("lines.txt");

/// Une variante du livre intégré.
#[derive(Clone, Debug)]
pub struct Line {
    pub name: String,
    /// Les coups depuis la position de départ.
    pub moves: Vec<Move>,
    /// Le seul camp qui la joue ; `None` : les deux.
    pub side: Option<Color>,
}

/// Les variantes de `text`, au format de [`LINES`], coups vérifiés.
pub fn parse_lines(text: &str) -> Result<Vec<Line>, String> {
    let mut lines = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let context = |err: String| format!("line {}: {err}", number + 1);
        let (name, moves) = line
            .split_once(':')
            .ok_or_else(|| context("expected '<name> : <moves>'".to_string()))?;
        let mut board = Board::startpos();
        let mut played = Vec::new();
        // Les numéros de coups (`1.`, `12.`, `3...`) sont facultatifs.
        for text in moves
            .split_whitespace()
            .filter(|token| !token.ends_with('.'))
        {
            let mv = san::parse(&board, text).map_err(context)?;
            board.make_move(mv);
            played.push(mv);
        }
        if played.is_empty() {
            return Err(context("no moves".to_string()));
        }
        let name = name.trim();
        let (name, side) = if let Some(name) = name.strip_suffix("[blancs]") {
            (name, Some(Color::White))
        } else if let Some(name) = name.strip_suffix("[noirs]") {
            (name, Some(Color::Black))
        } else {
            (name, None)
        };
        lines.push(Line {
            name: name.trim_end().to_string(),
            moves: played,
            side,
        });
    }
    Ok(lines)
}

/// Un livre d'ouvertures : pour chaque position, des coups et leurs poids.
#[derive(Clone, Debug, Default)]
pub struct Book {
    /// Entrées triées par clé, puis du plus lourd au plus léger.
    entries: Vec<Entry>,
}

impl Book {
    /// Le livre intégré (lu une fois, à la première demande).
    pub fn builtin() -> &'static Book {
        static BOOK: OnceLock<Book> = OnceLock::new();
        BOOK.get_or_init(|| {
            let lines = parse_lines(LINES).expect("le livre intégré est vérifié par les tests");
            Book::from_lines(&lines)
        })
    }

    /// Livre des variantes `lines` : le poids d'un coup est le nombre de
    /// variantes qui le jouent dans sa position. Les coups d'une variante
    /// réservée à l'autre camp ne comptent pas.
    pub fn from_lines(lines: &[Line]) -> Book {
        let mut entries: Vec<Entry> = Vec::new();
        for line in lines {
            let mut board = Board::startpos();
            for &mv in &line.moves {
                if line.side.is_some_and(|side| side != board.side_to_move()) {
                    board.make_move(mv);
                    continue;
                }
                let key = polyglot::key(&board);
                let raw = polyglot::encode_move(mv);
                match entries.iter_mut().find(|e| e.key == key && e.mv == raw) {
                    Some(entry) => entry.weight = entry.weight.saturating_add(1),
                    None => entries.push(Entry {
                        key,
                        mv: raw,
                        weight: 1,
                        learn: 0,
                    }),
                }
                board.make_move(mv);
            }
        }
        Book::from_entries(entries)
    }

    /// Livre d'un fichier Polyglot.
    pub fn open(path: &Path) -> Result<Book, String> {
        let bytes = fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let entries =
            polyglot::parse(&bytes).map_err(|err| format!("{}: {err}", path.display()))?;
        Ok(Book::from_entries(entries))
    }

    fn from_entries(mut entries: Vec<Entry>) -> Book {
        entries.sort_by(|a, b| a.key.cmp(&b.key).then(b.weight.cmp(&a.weight)));
        Book { entries }
    }

    /// Nombre d'entrées (couples position et coup).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vrai si le livre est vide.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Coups du livre dans `board`, légaux et de poids non nul, avec leur
    /// poids, du plus joué au moins joué.
    pub fn moves(&self, board: &Board) -> Vec<(Move, u16)> {
        let key = polyglot::key(board);
        let start = self.entries.partition_point(|entry| entry.key < key);
        self.entries[start..]
            .iter()
            .take_while(|entry| entry.key == key)
            .filter(|entry| entry.weight > 0)
            .filter_map(|entry| Some((polyglot::decode_move(board, entry.mv)?, entry.weight)))
            .collect()
    }

    /// Un coup du livre dans `board`, tiré au sort en proportion de son
    /// poids, ou `None` si la position n'y figure pas.
    pub fn pick(&self, board: &Board, rng: &mut Rng) -> Option<Move> {
        let moves = self.moves(board);
        let total: usize = moves.iter().map(|&(_, weight)| usize::from(weight)).sum();
        if total == 0 {
            return None;
        }
        let mut draw = rng.below(total);
        for (mv, weight) in moves {
            let weight = usize::from(weight);
            if draw < weight {
                return Some(mv);
            }
            draw -= weight;
        }
        None
    }

    /// Le livre au format Polyglot.
    pub fn to_polyglot(&self) -> Vec<u8> {
        polyglot::write(&self.entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_after(moves: &[&str]) -> Board {
        let mut board = Board::startpos();
        for text in moves {
            let mv = san::parse(&board, text).unwrap();
            board.make_move(mv);
        }
        board
    }

    #[test]
    fn the_builtin_lines_are_legal() {
        let lines = parse_lines(LINES).unwrap();
        assert!(lines.len() >= 30, "{} variantes", lines.len());
        for line in &lines {
            assert!(
                (20..=32).contains(&line.moves.len()),
                "{} : {} demi-coups",
                line.name,
                line.moves.len()
            );
        }
        // Deux variantes ne se répètent pas.
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                assert_ne!(a.moves, b.moves, "{} et {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn the_builtin_book_answers_the_main_openings() {
        let book = Book::builtin();
        let start: Vec<String> = book
            .moves(&Board::startpos())
            .iter()
            .map(|&(mv, _)| mv.to_string())
            .collect();
        assert_eq!(start[0], "e2e4"); // le plus joué d'abord
        for mv in ["e2e4", "d2d4", "c2c4", "g1f3"] {
            assert!(start.contains(&mv.to_string()), "{start:?}");
        }
        // Les noirs ont plusieurs réponses.
        assert!(book.moves(&board_after(&["e4"])).len() >= 4);
        assert!(book.moves(&board_after(&["d4"])).len() >= 2);
        // Hors du livre : rien.
        assert!(book.moves(&board_after(&["a4", "h5"])).is_empty());
        // La scandinave ne sert qu'aux blancs : Prime ne la joue pas avec
        // les noirs, mais sait y répondre.
        let black: Vec<String> = book
            .moves(&board_after(&["e4"]))
            .iter()
            .map(|&(mv, _)| mv.to_string())
            .collect();
        assert!(!black.contains(&"d7d5".to_string()), "{black:?}");
        assert_eq!(book.moves(&board_after(&["e4", "d5"])).len(), 1);
    }

    #[test]
    fn a_line_can_serve_one_side() {
        let lines =
            parse_lines("a [blancs] : 1. e4 e5 2. Nf3\nb [noirs] : 1. d4 d5 2. c4").unwrap();
        assert_eq!(lines[0].name, "a");
        assert_eq!(lines[0].side, Some(Color::White));
        assert_eq!(lines[1].side, Some(Color::Black));
        let book = Book::from_lines(&lines);
        let count = |moves: &[&str]| book.moves(&board_after(moves)).len();
        assert_eq!(count(&[]), 1); // 1.e4 ; pas 1.d4
        assert_eq!(count(&["e4"]), 0);
        assert_eq!(count(&["e4", "e5"]), 1);
        assert_eq!(count(&["d4"]), 1); // 1...d5
        assert_eq!(count(&["d4", "d5"]), 0);
    }

    #[test]
    fn transpositions_meet_in_the_book() {
        // La partie italienne et les deux cavaliers se rejoignent.
        let book = Book::builtin();
        let italian = [
            "e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5", "c3", "Nf6", "d3", "d6",
        ];
        let two_knights = [
            "e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "d3", "Bc5", "c3", "d6",
        ];
        let a = book.moves(&board_after(&italian));
        let b = book.moves(&board_after(&two_knights));
        assert!(!a.is_empty());
        assert_eq!(a, b);
    }

    #[test]
    fn picks_follow_the_weights() {
        let lines = parse_lines("a : 1. e4 e5\nb : 1. e4 c5\nc : 1. e4 c5\nd : 1. d4 d5").unwrap();
        let book = Book::from_lines(&lines);
        assert_eq!(book.len(), 5);
        let after_e4 = board_after(&["e4"]);
        let moves: Vec<(String, u16)> = book
            .moves(&after_e4)
            .iter()
            .map(|&(mv, weight)| (mv.to_string(), weight))
            .collect();
        assert_eq!(moves, [("c7c5".to_string(), 2), ("e7e5".to_string(), 1)]);
        let mut rng = Rng::new(1);
        let mut c5 = 0;
        for _ in 0..3000 {
            match book.pick(&after_e4, &mut rng).unwrap().to_string().as_str() {
                "c7c5" => c5 += 1,
                "e7e5" => {}
                other => panic!("{other}"),
            }
        }
        assert!((1800..2200).contains(&c5), "{c5}");
        assert_eq!(book.pick(&board_after(&["e4", "e5"]), &mut rng), None);
    }

    #[test]
    fn the_builtin_book_round_trips_through_polyglot() {
        let book = Book::builtin();
        let bytes = book.to_polyglot();
        assert_eq!(bytes.len(), book.len() * polyglot::ENTRY_SIZE);
        let read = Book::from_entries(polyglot::parse(&bytes).unwrap());
        assert_eq!(read.entries, book.entries);
    }

    #[test]
    fn bad_lines_are_reported() {
        let err = parse_lines("# commentaire\n\nmauvaise : 1. e4 e5 2. Ke3").unwrap_err();
        assert_eq!(err, "line 3: illegal move 'Ke3'");
        assert!(parse_lines("sans deux-points 1. e4").is_err());
        assert!(parse_lines("vide :").is_err());
    }
}
