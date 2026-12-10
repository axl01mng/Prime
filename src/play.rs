//! Partie contre Prime, pour la page web (voir `web/` et le module `web`,
//! compilé pour WebAssembly seulement) : la position, les coups joués, la fin
//! de partie et le coup de Prime, pilotés par des commandes texte qui
//! répondent en JSON.
//!
//! | commande | effet |
//! |----------|-------|
//! | `new [<fen>]` | nouvelle partie, depuis la position initiale ou la position FEN |
//! | `play <coup>` | joue le coup (notation UCI : `e2e4`, `e7e8q`) s'il est légal |
//! | `undo [<n>]` | reprend les `n` derniers demi-coups (1 par défaut) |
//! | `go <niveau> <ms>` | Prime joue : un coup du livre, ou celui d'une recherche d'au plus `ms` millisecondes au niveau de force donné (0 à 20) |
//! | `go <niveau> clock <reste> <incrément>` | de même, avec une pendule : il reste `reste` millisecondes à Prime, qui en gagne `incrément` par coup |
//! | `analyze <demi-coups> <ms>` | rien : la recherche, à pleine force et pendant `ms` millisecondes, de la position atteinte après ce nombre de demi-coups de la partie |
//! | `book on`, `book off` | livre d'ouvertures utilisé ou non (oui par défaut) |
//! | `seed <n>` | graine des tirages au sort (livre, niveaux de force) |
//! | `state` | rien : l'état de la partie seulement |
//! | `about` | rien : la version de Prime et la force de chaque niveau |
//!
//! `about` répond `{"name":"Prime","version":"1.4.0","max_level":20,
//! "elo":[380,…]}`, la force en points Elo des niveaux 0 à 19
//! ([`ELO_OF_LEVEL`]). `analyze` répond `{"ply":12,"best":"g1f3",
//! "san":"Nf3","depth":14,"score":"cp 31"}`, le meilleur coup et le score
//! du point de vue du camp au trait. Toute autre commande répond par l'état
//! de la partie :
//! `{"fen":"…","turn":"white","status":"playing","check":false,"book":true,
//! "legal":["e2e4",…],"moves":["e4",…],"uci":["e2e4",…]}`. Le statut vaut
//! `playing`, `checkmate`, `stalemate`, `repetition` (triple répétition),
//! `fifty` (50 coups sans prise ni coup de pion) ou `material` (matériel
//! insuffisant pour mater) ; `book` dit si le livre est utilisé. `go` y
//! ajoute le coup joué (`"move":"e7e5","san":"e5","from_book":false`) et,
//! après une recherche, sa profondeur et son score
//! (`"depth":12,"score":"cp 25"`, ou `"mate 3"`). Une commande refusée
//! répond `{"error":"…"}`, sans rien changer. Pendant une recherche, chaque
//! profondeur achevée est annoncée par une ligne `info` du protocole UCI.

use std::fmt::Write as _;
use std::time::Duration;

use crate::board::Board;
use crate::book::Book;
use crate::moves::Move;
use crate::rng::Rng;
use crate::san;
use crate::search::{Limits, Searcher, UciScore};
use crate::skill::{Skill, ELO_OF_LEVEL, MAX_LEVEL};
use crate::timeman::{clock_budget, movetime_budget, TimeBudget};
use crate::types::Color;

/// Taille de la table de transposition, en mégaoctets.
const HASH_MB: usize = 32;

/// Temps de réflexion maximal de `go` et `analyze`, en millisecondes.
const MAX_THINK_MS: u64 = 60_000;

/// Temps mis de côté, sur une pendule, pour les échanges avec la page, en
/// millisecondes.
const CLOCK_OVERHEAD_MS: u64 = 50;

/// Coup joué par Prime.
struct Played {
    mv: Move,
    san: String,
    book: bool,
    /// Profondeur et score de la recherche (pas pour un coup du livre).
    search: Option<(u32, String)>,
}

/// Une partie contre Prime.
pub struct Game {
    board: Board,
    /// Coups joués depuis la position de départ, et leur notation
    /// algébrique.
    moves: Vec<Move>,
    sans: Vec<String>,
    searcher: Searcher,
    book: bool,
    rng: Rng,
}

impl Game {
    /// Partie depuis la position initiale, livre compris, graine 0.
    pub fn new() -> Game {
        Game {
            board: Board::startpos(),
            moves: Vec::new(),
            sans: Vec::new(),
            searcher: Searcher::with_hash_mb(HASH_MB),
            book: true,
            rng: Rng::new(0),
        }
    }

    /// Exécute une commande (voir le module) et rend sa réponse en JSON.
    /// `info` reçoit les lignes `info` d'une recherche.
    pub fn command(&mut self, line: &str, info: &mut dyn FnMut(&str)) -> String {
        let line = line.trim();
        let (name, args) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(name, args)| (name, args.trim()));
        let played = match name {
            "new" => self.new_game(args).map(|()| None),
            "play" => self.play(args).map(|()| None),
            "undo" => self.undo(args).map(|()| None),
            "go" => self.go(args, info).map(Some),
            "book" => self.set_book(args).map(|()| None),
            "seed" => self.set_seed(args).map(|()| None),
            "state" => Ok(None),
            "about" => return about(),
            "analyze" => return self.analyze(args).unwrap_or_else(|err| error(&err)),
            _ => Err(format!("unknown command: {name}")),
        };
        match played {
            Ok(played) => self.state(played.as_ref()),
            Err(err) => error(&err),
        }
    }

    /// `new [<fen>]`.
    fn new_game(&mut self, fen: &str) -> Result<(), String> {
        self.board = if fen.is_empty() {
            Board::startpos()
        } else {
            Board::from_fen(fen).map_err(|err| err.to_string())?
        };
        self.moves.clear();
        self.sans.clear();
        self.searcher.clear();
        Ok(())
    }

    /// `book on|off`.
    fn set_book(&mut self, setting: &str) -> Result<(), String> {
        self.book = match setting {
            "on" => true,
            "off" => false,
            _ => return Err("expected: book on|off".to_string()),
        };
        Ok(())
    }

    /// `seed <n>`.
    fn set_seed(&mut self, seed: &str) -> Result<(), String> {
        let seed = seed
            .parse::<u64>()
            .map_err(|_| "expected: seed <number>".to_string())?;
        self.rng = Rng::new(seed);
        Ok(())
    }

    /// `play <coup>`.
    fn play(&mut self, text: &str) -> Result<(), String> {
        if self.status() != "playing" {
            return Err("the game is over".to_string());
        }
        let mv = self
            .board
            .parse_uci_move(text)
            .ok_or_else(|| format!("illegal move: {text}"))?;
        self.push(mv);
        Ok(())
    }

    /// `undo [<n>]`.
    fn undo(&mut self, count: &str) -> Result<(), String> {
        let count = if count.is_empty() {
            1
        } else {
            count
                .parse::<usize>()
                .map_err(|_| "expected: undo [<count>]".to_string())?
        };
        for _ in 0..count.min(self.moves.len()) {
            let mv = self.moves.pop().expect("un coup à reprendre");
            self.sans.pop();
            self.board.unmake_move(mv);
        }
        Ok(())
    }

    /// `go <niveau> <ms>` ou `go <niveau> clock <reste> <incrément>` : le
    /// coup de Prime, joué.
    fn go(&mut self, args: &str, info: &mut dyn FnMut(&str)) -> Result<Played, String> {
        let usage = || {
            format!(
                "expected: go <level 0-{MAX_LEVEL}> <milliseconds> \
                 or go <level 0-{MAX_LEVEL}> clock <milliseconds left> <increment>"
            )
        };
        let number = |word: &str| word.parse::<u64>().map_err(|_| usage());
        let words: Vec<&str> = args.split_whitespace().collect();
        let (level, budget) = match words[..] {
            [level, millis] => {
                let time = Duration::from_millis(number(millis)?.clamp(1, MAX_THINK_MS));
                let budget = TimeBudget {
                    soft: time * 3 / 5,
                    hard: time,
                    adaptive: false,
                };
                (number(level)?, budget)
            }
            [level, "clock", left, increment] => {
                let budget = clock_budget(
                    Duration::from_millis(number(left)?),
                    Duration::from_millis(number(increment)?),
                    None,
                    Duration::from_millis(CLOCK_OVERHEAD_MS),
                );
                // Jamais plus de MAX_THINK_MS, même avec beaucoup de temps.
                let most = movetime_budget(Duration::from_millis(MAX_THINK_MS), Duration::ZERO);
                let most = TimeBudget {
                    adaptive: true,
                    ..most
                };
                (number(level)?, budget.min(most))
            }
            _ => return Err(usage()),
        };
        if level > u64::from(MAX_LEVEL) {
            return Err(usage());
        }
        if self.status() != "playing" {
            return Err("the game is over".to_string());
        }
        if self.book {
            if let Some(mv) = Book::builtin().pick(&self.board, &mut self.rng) {
                return Ok(self.push_played(mv, true, None));
            }
        }
        let skill = Skill::level(level as u32);
        let mut limits = Limits {
            soft_time: Some(budget.soft),
            hard_time: Some(budget.hard),
            adaptive_time: budget.adaptive,
            ..Limits::default()
        };
        skill.restrict(&mut limits);
        let mut board = self.board.clone();
        let result = self
            .searcher
            .think(&mut board, &limits, |result| info(&result.uci_info()));
        let mv = skill
            .pick(&result, &mut self.rng)
            .expect("une partie en cours a un coup légal");
        let search = Some((result.depth, UciScore(result.score).to_string()));
        Ok(self.push_played(mv, false, search))
    }

    /// `analyze <demi-coups> <ms>` : la recherche de la position atteinte
    /// après ce nombre de demi-coups de la partie, sans rien jouer.
    fn analyze(&mut self, args: &str) -> Result<String, String> {
        let usage = || "expected: analyze <plies> <milliseconds>".to_string();
        let mut args = args.split_whitespace().map(str::parse::<usize>);
        let (Some(Ok(ply)), Some(Ok(millis)), None) = (args.next(), args.next(), args.next())
        else {
            return Err(usage());
        };
        if ply > self.moves.len() {
            return Err(format!("the game has {} plies", self.moves.len()));
        }
        let mut board = self.board.clone();
        for &mv in self.moves[ply..].iter().rev() {
            board.unmake_move(mv);
        }
        if board.legal_moves().is_empty() {
            return Err("no legal move to analyze".to_string());
        }
        let time = Duration::from_millis((millis as u64).clamp(1, MAX_THINK_MS));
        let limits = Limits {
            soft_time: Some(time * 3 / 5),
            hard_time: Some(time),
            ..Limits::default()
        };
        let result = self.searcher.think(&mut board, &limits, |_| {});
        let best = result
            .best_move
            .expect("une position avec des coups légaux a un meilleur coup");
        let mut json = format!("{{\"ply\":{ply},\"best\":\"{best}\",\"san\":");
        push_string(&mut json, &san::format(&board, best));
        let _ = write!(json, ",\"depth\":{},\"score\":", result.depth);
        push_string(&mut json, &UciScore(result.score).to_string());
        json.push('}');
        Ok(json)
    }

    /// Joue `mv` (légal) et le note.
    fn push(&mut self, mv: Move) {
        self.sans.push(san::format(&self.board, mv));
        self.moves.push(mv);
        self.board.make_move(mv);
    }

    fn push_played(&mut self, mv: Move, book: bool, search: Option<(u32, String)>) -> Played {
        self.push(mv);
        Played {
            mv,
            san: self.sans.last().expect("le coup vient d'être noté").clone(),
            book,
            search,
        }
    }

    /// Où en est la partie : `playing`, ou la raison de sa fin.
    fn status(&self) -> &'static str {
        let board = &self.board;
        if board.legal_moves().is_empty() {
            if board.in_check() {
                "checkmate"
            } else {
                "stalemate"
            }
        } else if board.repetitions() >= 2 {
            "repetition"
        } else if board.halfmove_clock() >= 100 {
            "fifty"
        } else if board.insufficient_material() {
            "material"
        } else {
            "playing"
        }
    }

    /// État de la partie en JSON, avec le coup que Prime vient de jouer.
    fn state(&self, played: Option<&Played>) -> String {
        let mut json = String::from("{\"fen\":");
        push_string(&mut json, &self.board.to_fen());
        let turn = match self.board.side_to_move() {
            Color::White => "white",
            Color::Black => "black",
        };
        let _ = write!(
            json,
            ",\"turn\":\"{turn}\",\"status\":\"{}\",\"check\":{},\"book\":{}",
            self.status(),
            self.board.in_check(),
            self.book
        );
        json.push_str(",\"legal\":");
        let legal: Vec<String> = self
            .board
            .legal_moves()
            .iter()
            .map(|mv| mv.to_string())
            .collect();
        push_list(&mut json, &legal);
        json.push_str(",\"moves\":");
        push_list(&mut json, &self.sans);
        json.push_str(",\"uci\":");
        let uci: Vec<String> = self.moves.iter().map(|mv| mv.to_string()).collect();
        push_list(&mut json, &uci);
        if let Some(played) = played {
            let _ = write!(json, ",\"move\":\"{}\",\"san\":", played.mv);
            push_string(&mut json, &played.san);
            let _ = write!(json, ",\"from_book\":{}", played.book);
            if let Some((depth, score)) = &played.search {
                let _ = write!(json, ",\"depth\":{depth},\"score\":");
                push_string(&mut json, score);
            }
        }
        json.push('}');
        json
    }
}

impl Default for Game {
    fn default() -> Game {
        Game::new()
    }
}

/// Réponse d'une commande refusée.
fn error(message: &str) -> String {
    let mut json = String::from("{\"error\":");
    push_string(&mut json, message);
    json.push('}');
    json
}

/// Réponse de `about` : la version de Prime et la force de ses niveaux.
fn about() -> String {
    let elo: Vec<String> = ELO_OF_LEVEL.iter().map(u32::to_string).collect();
    format!(
        "{{\"name\":\"Prime\",\"version\":\"{}\",\"max_level\":{MAX_LEVEL},\"elo\":[{}]}}",
        env!("CARGO_PKG_VERSION"),
        elo.join(",")
    )
}

/// Ajoute `text` à `json`, en chaîne JSON.
fn push_string(json: &mut String, text: &str) {
    json.push('"');
    for c in text.chars() {
        match c {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(json, "\\u{:04x}", c as u32);
            }
            c => json.push(c),
        }
    }
    json.push('"');
}

/// Ajoute `items` à `json`, en liste de chaînes JSON.
fn push_list(json: &mut String, items: &[String]) {
    json.push('[');
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        push_string(json, item);
    }
    json.push(']');
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Envoie les commandes et rend la dernière réponse.
    fn run(game: &mut Game, commands: &[&str]) -> String {
        let mut reply = String::new();
        for command in commands {
            reply = game.command(command, &mut |_| {});
        }
        reply
    }

    /// Valeur du champ `name` d'une réponse, telle qu'écrite.
    fn field<'a>(json: &'a str, name: &str) -> &'a str {
        let start = json
            .find(&format!("\"{name}\":"))
            .unwrap_or_else(|| panic!("{name} absent : {json}"))
            + name.len()
            + 3;
        let rest = &json[start..];
        let end = if rest.starts_with('[') {
            rest.find(']').unwrap() + 1
        } else if let Some(stripped) = rest.strip_prefix('"') {
            stripped.find('"').unwrap() + 2
        } else {
            rest.find([',', '}']).unwrap()
        };
        &rest[..end]
    }

    #[test]
    fn a_new_game_starts_from_the_initial_position() {
        let reply = Game::new().command("state", &mut |_| {});
        assert_eq!(
            field(&reply, "fen"),
            "\"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\""
        );
        assert_eq!(field(&reply, "turn"), "\"white\"");
        assert_eq!(field(&reply, "status"), "\"playing\"");
        assert_eq!(field(&reply, "check"), "false");
        assert_eq!(field(&reply, "moves"), "[]");
        assert_eq!(field(&reply, "legal").matches(',').count(), 19);
        assert!(!reply.contains("\"move\""));
    }

    #[test]
    fn moves_are_played_noted_and_taken_back() {
        let mut game = Game::new();
        let reply = run(&mut game, &["play e2e4", "play e7e5", "play g1f3"]);
        assert_eq!(field(&reply, "moves"), r#"["e4","e5","Nf3"]"#);
        assert_eq!(field(&reply, "uci"), r#"["e2e4","e7e5","g1f3"]"#);
        assert_eq!(field(&reply, "turn"), "\"black\"");
        // Un coup illégal est refusé, sans rien changer.
        let error = game.command("play e1e2", &mut |_| {});
        assert_eq!(error, r#"{"error":"illegal move: e1e2"}"#);
        assert_eq!(
            field(&game.command("state", &mut |_| {}), "uci"),
            r#"["e2e4","e7e5","g1f3"]"#
        );
        let reply = run(&mut game, &["undo"]);
        assert_eq!(field(&reply, "moves"), r#"["e4","e5"]"#);
        let reply = run(&mut game, &["undo 5"]);
        assert_eq!(field(&reply, "moves"), "[]");
        assert_eq!(
            field(&reply, "fen"),
            "\"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\""
        );
        let reply = run(&mut game, &["new 8/8/4k3/8/8/3K4/4P3/8 w - - 0 1"]);
        assert_eq!(field(&reply, "fen"), "\"8/8/4k3/8/8/3K4/4P3/8 w - - 0 1\"");
        assert!(game
            .command("new 8/8/8 w", &mut |_| {})
            .starts_with("{\"error\":"));
    }

    #[test]
    fn the_end_of_the_game_is_recognised() {
        // Mat du berger : la partie est finie, plus aucun coup accepté.
        let mut game = Game::new();
        let reply = run(
            &mut game,
            &[
                "play e2e4",
                "play e7e5",
                "play d1h5",
                "play b8c6",
                "play f1c4",
                "play g8f6",
                "play h5f7",
            ],
        );
        assert_eq!(field(&reply, "status"), "\"checkmate\"");
        assert_eq!(field(&reply, "check"), "true");
        assert_eq!(field(&reply, "legal"), "[]");
        assert_eq!(
            field(&reply, "moves"),
            r#"["e4","e5","Qh5","Nc6","Bc4","Nf6","Qxf7#"]"#
        );
        for command in ["play a7a6", "go 20 100"] {
            assert_eq!(
                game.command(command, &mut |_| {}),
                r#"{"error":"the game is over"}"#
            );
        }
        // Pat, matériel insuffisant, 50 coups.
        let status = |fen: &str, moves: &[&str]| {
            let mut game = Game::new();
            let mut commands = vec![format!("new {fen}")];
            commands.extend(moves.iter().map(|mv| format!("play {mv}")));
            let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
            field(&run(&mut game, &commands), "status").to_string()
        };
        assert_eq!(
            status("k7/8/1Q6/8/8/8/8/7K b - - 0 1", &[]),
            "\"stalemate\""
        );
        assert_eq!(
            status("8/8/4k3/8/8/3K4/8/6N1 w - - 0 1", &[]),
            "\"material\""
        );
        assert_eq!(
            status("8/8/4k3/8/8/3K4/8/6R1 w - - 99 80", &[]),
            "\"playing\""
        );
        assert_eq!(
            status("8/8/4k3/8/8/3K4/8/6R1 w - - 99 80", &["g1g2"]),
            "\"fifty\""
        );
        // Triple répétition : la position initiale pour la troisième fois.
        let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8"];
        let mut game = Game::new();
        for (round, expected) in [(1, "\"playing\""), (2, "\"repetition\"")] {
            let commands: Vec<String> = shuffle.iter().map(|mv| format!("play {mv}")).collect();
            let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
            assert_eq!(
                field(&run(&mut game, &commands), "status"),
                expected,
                "{round}"
            );
        }
    }

    #[test]
    fn prime_plays_from_the_book_or_searches() {
        // Livre : un coup de la position initiale, toujours le même pour une
        // même graine.
        let book_move = |seed: u64| {
            let mut game = Game::new();
            let reply = run(&mut game, &[&format!("seed {seed}"), "go 20 1000"]);
            assert_eq!(field(&reply, "from_book"), "true");
            assert!(!reply.contains("\"depth\""));
            field(&reply, "move").to_string()
        };
        assert_eq!(book_move(7), book_move(7));
        // Sans livre : une recherche, annoncée profondeur par profondeur.
        let mut game = Game::new();
        let mut infos = Vec::new();
        game.command("book off", &mut |_| {});
        let reply = game.command("go 3 2000", &mut |line| infos.push(line.to_string()));
        assert_eq!(field(&reply, "from_book"), "false");
        assert_eq!(field(&reply, "depth"), "4");
        assert_eq!(infos.len(), 4);
        assert!(infos[3].starts_with("info depth 4 "), "{infos:?}");
        let mv = field(&reply, "move").trim_matches('"');
        assert!(Board::startpos().parse_uci_move(mv).is_some(), "{mv}");
        assert_eq!(field(&reply, "turn"), "\"black\"");
        assert_eq!(field(&reply, "book"), "false");
        // Pleine force, temps court : un coup quand même.
        let reply = game.command("go 20 50", &mut |_| {});
        assert!(reply.contains("\"move\""), "{reply}");
        assert_eq!(field(&reply, "turn"), "\"white\"");
    }

    #[test]
    fn prime_plays_on_a_clock() {
        let mut game = Game::new();
        game.command("book off", &mut |_| {});
        // Presque plus de temps : un coup quand même, aussitôt.
        let start = std::time::Instant::now();
        let reply = game.command("go 20 clock 10 0", &mut |_| {});
        assert!(start.elapsed() < Duration::from_millis(1_000));
        assert_eq!(field(&reply, "from_book"), "false");
        assert_eq!(field(&reply, "turn"), "\"black\"");
        // Une partie en 3 minutes, plus 2 secondes par coup : une vraie
        // recherche, bien en deçà du reste.
        let start = std::time::Instant::now();
        let reply = game.command("go 20 clock 180000 2000", &mut |_| {});
        assert!(start.elapsed() < Duration::from_millis(20_000));
        assert!(
            field(&reply, "depth").parse::<u32>().unwrap() > 1,
            "{reply}"
        );
        assert_eq!(field(&reply, "turn"), "\"white\"");
    }

    #[test]
    fn analyze_searches_a_position_of_the_game_without_playing() {
        let mut game = Game::new();
        let before = run(
            &mut game,
            &[
                "play e2e4",
                "play e7e5",
                "play d1h5",
                "play b8c6",
                "play f1c4",
                "play g8f6",
            ],
        );
        // Après 6 demi-coups, les Blancs matent en un coup.
        let reply = game.command("analyze 6 2000", &mut |_| {});
        assert_eq!(field(&reply, "ply"), "6");
        assert_eq!(field(&reply, "best"), "\"h5f7\"");
        assert_eq!(field(&reply, "san"), "\"Qxf7#\"");
        assert_eq!(field(&reply, "score"), "\"mate 1\"");
        // Avant le dernier coup noir, et depuis le début : un coup du camp
        // au trait.
        let reply = game.command("analyze 5 100", &mut |_| {});
        assert!(
            Board::from_fen("r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3")
                .unwrap()
                .parse_uci_move(field(&reply, "best").trim_matches('"'))
                .is_some(),
            "{reply}"
        );
        let reply = game.command("analyze 0 100", &mut |_| {});
        assert!(
            Board::startpos()
                .parse_uci_move(field(&reply, "best").trim_matches('"'))
                .is_some(),
            "{reply}"
        );
        // La partie n'a pas bougé.
        assert_eq!(game.command("state", &mut |_| {}), before);
        // Une position sans coup légal, ou au-delà de la partie : refusée.
        game.command("play h5f7", &mut |_| {});
        assert_eq!(
            game.command("analyze 7 100", &mut |_| {}),
            "{\"error\":\"no legal move to analyze\"}"
        );
        assert_eq!(
            game.command("analyze 8 100", &mut |_| {}),
            "{\"error\":\"the game has 7 plies\"}"
        );
    }

    #[test]
    fn bad_commands_are_refused() {
        let mut game = Game::new();
        let go = "expected: go <level 0-20> <milliseconds> \
                  or go <level 0-20> clock <milliseconds left> <increment>";
        for (command, error) in [
            ("castle", "unknown command: castle"),
            ("go", go),
            ("go 21 100", go),
            ("go 5 fast", go),
            ("go 5 clock 1000", go),
            ("go 5 clock 1000 -1", go),
            ("analyze", "expected: analyze <plies> <milliseconds>"),
            ("analyze 0 x", "expected: analyze <plies> <milliseconds>"),
            ("analyze 1 100", "the game has 0 plies"),
            ("book maybe", "expected: book on|off"),
            ("seed x", "expected: seed <number>"),
            ("undo all", "expected: undo [<count>]"),
        ] {
            assert_eq!(
                game.command(command, &mut |_| {}),
                format!("{{\"error\":\"{error}\"}}"),
                "{command}"
            );
        }
        let mut json = String::new();
        push_string(&mut json, "a\"b\\c\n");
        assert_eq!(json, r#""a\"b\\c\u000a""#);
    }

    #[test]
    fn about_gives_the_version_and_the_strength_of_each_level() {
        let reply = Game::new().command("about", &mut |_| {});
        assert_eq!(
            field(&reply, "version"),
            format!("\"{}\"", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(field(&reply, "max_level"), "20");
        let elo = field(&reply, "elo");
        assert_eq!(elo.matches(',').count(), 19, "{elo}");
        assert!(elo.starts_with(&format!("[{},", ELO_OF_LEVEL[0])), "{elo}");
        assert!(!reply.contains("\"fen\""));
    }
}
