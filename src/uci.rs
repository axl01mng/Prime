//! Protocole UCI (Universal Chess Interface).
//!
//! Le moteur lit les commandes de l'interface graphique sur l'entrée standard
//! et répond sur la sortie standard. La recherche tourne dans un fil
//! d'exécution à part : pendant qu'elle cherche, le moteur continue de lire les
//! commandes. Il peut ainsi répondre à `isready` ou s'arrêter sur `stop`.
//!
//! | commande | effet |
//! |----------|-------|
//! | `uci` | identification, options, puis `uciok` |
//! | `isready` | `readyok`, immédiatement, même pendant une recherche |
//! | `setoption name <nom> [value <valeur>]` | règle une option |
//! | `ucinewgame` | nouvelle partie (table de transposition et historiques vidés) |
//! | `position (startpos \| fen <fen>) [moves <coup>...]` | fixe la position |
//! | `go [<paramètre>...]` | lance la recherche (voir [`GoCommand`]) |
//! | `stop` | arrête la recherche, qui donne aussitôt son meilleur coup |
//! | `quit` | quitte le programme |
//! | `d` | hors norme : affiche la position courante |
//!
//! `debug`, `register` et `ponderhit` sont acceptés et sans effet : Prime ne
//! réfléchit pas pendant le temps de l'adversaire (« ponder ») et ne déclare
//! donc pas l'option `Ponder`.
//!
//! Options :
//! - `Hash` : taille de la table de transposition, en mégaoctets ;
//! - `Clear Hash` : vide la table de transposition et les historiques ;
//! - `Threads` : nombre de fils de recherche (voir la recherche parallèle
//!   dans [`crate::search`]) ;
//! - `MultiPV` : nombre de variantes à chercher, chacune avec un premier coup
//!   différent, et à afficher (`info … multipv 1 …`, `multipv 2`…) ;
//! - `Skill Level` : niveau de force, de 0 à 20 (pleine force, par défaut ;
//!   voir [`crate::skill`]) ;
//! - `UCI_LimitStrength`, `UCI_Elo` : jouer à la force demandée, en points
//!   Elo, plutôt qu'au niveau `Skill Level` ;
//! - `Move Overhead` : le temps (en millisecondes) réservé à chaque coup pour
//!   la latence entre le moteur et l'interface ;
//! - `Use NNUE` : évaluation par le réseau intégré (par défaut), ou par
//!   l'évaluation classique ;
//! - `OwnBook` : jouer les coups du livre d'ouvertures tant que la position y
//!   figure. Désactivé par défaut : une interface ou un testeur qui ne pense
//!   pas à le couper ferait jouer à Prime les ouvertures de son livre au lieu
//!   de celles qu'il lui donne. Le livre ne répond qu'aux coups de partie
//!   (`go` avec une pendule ou `movetime`) : une analyse cherche toujours.
//!   La partie contre Prime de la page web garde son livre (voir
//!   [`crate::play`]) ;
//! - `Book File` : un livre au format Polyglot, à la place du livre intégré
//!   (voir [`crate::book`]) ;
//! - `SyzygyPath` : dossier des tables de finales Syzygy (plusieurs dossiers
//!   séparés par `;` sous Windows, par `:` ailleurs ; vide : aucune table) ;
//! - `SyzygyProbeDepth` : profondeur restante minimale pour consulter les
//!   tables dans l'arbre, quand la position a autant de pièces que la
//!   limite ;
//! - `Syzygy50MoveRule` : un gain que la règle des 50 coups annule compte
//!   (presque) comme une nulle ;
//! - `SyzygyProbeLimit` : nombre maximal de pièces, rois compris, des
//!   positions consultées.
//!
//! Les options des niveaux de force et des tables de finales portent les noms
//! de Stockfish, que les interfaces connaissent (voir [`crate::syzygy`]).

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::board::Board;
use crate::book::Book;
use crate::moves::Move;
use crate::rng::Rng;
use crate::search::tt::{DEFAULT_HASH_MB, MAX_HASH_MB};
use crate::search::{
    Evaluator, Limits, SearchResult, Searcher, SyzygySettings, MAX_DEPTH, MAX_THREADS,
};
use crate::skill::{Skill, MAX_ELO, MAX_LEVEL, MIN_ELO};
use crate::syzygy::Tablebases;
use crate::timeman::{clock_budget, movetime_budget};
use crate::types::Color;
use crate::{ENGINE_AUTHOR, ENGINE_NAME, ENGINE_VERSION};

/// Valeur par défaut de l'option `Move Overhead`, en millisecondes.
const DEFAULT_MOVE_OVERHEAD: u64 = 30;

/// Valeur maximale de l'option `Move Overhead`, en millisecondes.
const MAX_MOVE_OVERHEAD: u64 = 5_000;

/// Valeur maximale de l'option `MultiPV` : aucune position n'a autant de
/// coups légaux.
const MAX_MULTIPV: usize = 256;

/// Graine du tirage des coups du livre : l'horloge, pour que Prime varie ses
/// ouvertures d'une partie à l'autre.
fn clock_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

/// Valeur maximale de l'option `SyzygyProbeDepth`.
const MAX_SYZYGY_PROBE_DEPTH: u32 = 100;

/// Valeur maximale de l'option `SyzygyProbeLimit` : les plus grandes tables
/// Syzygy ont 7 pièces.
const MAX_SYZYGY_PROBE_LIMIT: usize = 7;

/// Boucle principale : lit les commandes sur l'entrée standard jusqu'à `quit`.
///
/// Si l'entrée se termine sans `quit` (commandes envoyées par un script), une
/// recherche limitée en cours va à son terme et donne son coup ; une recherche
/// infinie est arrêtée.
pub fn run() -> io::Result<()> {
    let mut engine = UciEngine::new(io::stdout());
    for line in io::stdin().lock().lines() {
        if !engine.handle(&line?) {
            return Ok(());
        }
    }
    engine.finish();
    Ok(())
}

/// Écrit une ligne et vide le tampon, pour que l'interface la reçoive tout de
/// suite. Une erreur d'écriture signifie que l'interface a fermé la sortie :
/// il n'y a alors plus personne à prévenir, elle est ignorée.
fn send<W: Write>(out: &Mutex<W>, line: &str) {
    let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Paramètres de la commande `go`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoCommand {
    /// `searchmoves <coup>...` : coups à examiner à la racine.
    pub search_moves: Vec<String>,
    /// `wtime`, `btime` : temps restant à la pendule de chaque camp.
    pub white_time: Option<Duration>,
    pub black_time: Option<Duration>,
    /// `winc`, `binc` : incrément par coup de chaque camp.
    pub white_increment: Option<Duration>,
    pub black_increment: Option<Duration>,
    /// `movestogo` : coups à jouer avant le prochain contrôle de temps.
    pub moves_to_go: Option<u32>,
    /// `depth` : profondeur maximale, en demi-coups.
    pub depth: Option<u32>,
    /// `nodes` : nombre maximal de nœuds.
    pub nodes: Option<u64>,
    /// `mate` : chercher un mat en ce nombre de coups.
    pub mate: Option<u32>,
    /// `movetime` : temps exact à consacrer au coup.
    pub move_time: Option<Duration>,
    /// `infinite` : chercher jusqu'à `stop`.
    pub infinite: bool,
}

impl GoCommand {
    /// Lit les paramètres qui suivent `go`. `ponder` est accepté et ignoré.
    pub fn parse(args: &str) -> Result<GoCommand, String> {
        const KEYWORDS: [&str; 12] = [
            "searchmoves",
            "ponder",
            "wtime",
            "btime",
            "winc",
            "binc",
            "movestogo",
            "depth",
            "nodes",
            "mate",
            "movetime",
            "infinite",
        ];

        let mut go = GoCommand::default();
        let mut tokens = args.split_whitespace().peekable();
        while let Some(keyword) = tokens.next() {
            let mut value = || {
                tokens
                    .next()
                    .ok_or_else(|| format!("missing value after '{keyword}'"))
            };
            match keyword {
                "searchmoves" => {
                    while let Some(mv) = tokens.next_if(|token| !KEYWORDS.contains(token)) {
                        go.search_moves.push(mv.to_string());
                    }
                }
                "ponder" => {}
                "infinite" => go.infinite = true,
                "wtime" => go.white_time = Some(parse_millis(keyword, value()?)?),
                "btime" => go.black_time = Some(parse_millis(keyword, value()?)?),
                "winc" => go.white_increment = Some(parse_millis(keyword, value()?)?),
                "binc" => go.black_increment = Some(parse_millis(keyword, value()?)?),
                "movetime" => go.move_time = Some(parse_millis(keyword, value()?)?),
                "movestogo" => go.moves_to_go = Some(parse_number(keyword, value()?)?),
                "depth" => go.depth = Some(parse_number(keyword, value()?)?),
                "nodes" => go.nodes = Some(parse_number(keyword, value()?)?),
                "mate" => go.mate = Some(parse_number(keyword, value()?)?),
                other => return Err(format!("unknown go parameter '{other}'")),
            }
        }
        Ok(go)
    }

    /// Vrai si la commande demande un coup de partie : à la pendule ou en un
    /// temps donné, sans autre limite ni restriction des coups. Le livre
    /// d'ouvertures ne répond qu'à celle-là : une analyse doit chercher.
    fn wants_a_game_move(&self) -> bool {
        (self.white_time.is_some() || self.black_time.is_some() || self.move_time.is_some())
            && !self.infinite
            && self.depth.is_none()
            && self.nodes.is_none()
            && self.mate.is_none()
            && self.search_moves.is_empty()
    }

    /// Vrai si la commande ne fixe aucune limite : la recherche dure alors
    /// jusqu'à `stop`, comme avec `infinite`.
    fn is_unlimited(&self) -> bool {
        self.white_time.is_none()
            && self.black_time.is_none()
            && self.move_time.is_none()
            && self.depth.is_none()
            && self.nodes.is_none()
            && self.mate.is_none()
    }
}

/// Durée en millisecondes. Certaines interfaces envoient un temps négatif
/// quand la pendule est dépassée : il compte pour zéro.
fn parse_millis(keyword: &str, text: &str) -> Result<Duration, String> {
    let millis: i64 = parse_number(keyword, text)?;
    Ok(Duration::from_millis(millis.max(0) as u64))
}

fn parse_number<T: std::str::FromStr>(keyword: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("invalid value '{text}' for '{keyword}'"))
}

/// Recherche en cours dans son fil d'exécution.
struct RunningSearch {
    /// Le fil rend le moteur de recherche quand il se termine.
    handle: JoinHandle<Searcher>,
    /// Recherche infinie : elle ne donne son coup qu'après `stop`.
    infinite: bool,
}

/// État du moteur entre deux commandes UCI. Les réponses sont écrites dans
/// `W` (la sortie standard, ou un tampon dans les tests).
pub struct UciEngine<W: Write + Send + 'static> {
    out: Arc<Mutex<W>>,
    board: Board,
    move_overhead: Duration,
    /// Taille demandée pour la table de transposition (option `Hash`).
    hash_mb: usize,
    /// Taille effective de la table de transposition.
    applied_hash_mb: usize,
    /// Vider la table dès que le moteur de recherche est disponible.
    clear_hash_pending: bool,
    /// Nombre de fils de recherche demandé (option `Threads`).
    threads: usize,
    /// Nombre de variantes à chercher (option `MultiPV`).
    multipv: usize,
    /// Niveau de force (option `Skill Level`), ou force en Elo (options
    /// `UCI_LimitStrength` et `UCI_Elo`).
    skill_level: u32,
    limit_strength: bool,
    uci_elo: u32,
    /// Évaluation par le réseau (option `Use NNUE`).
    use_nnue: bool,
    /// Tables de finales (option `SyzygyPath`), et réglages de leur
    /// consultation (les autres options `Syzygy…`).
    tablebases: Option<Arc<Tablebases>>,
    syzygy: SyzygySettings,
    /// Livre d'ouvertures : utilisé ou non (option `OwnBook`), et lequel
    /// (option `Book File` ; `None` : le livre intégré).
    own_book: bool,
    book: Option<Book>,
    /// Tirage au sort des coups du livre.
    rng: Rng,
    /// Moteur de recherche au repos ; pendant une recherche, il est prêté au
    /// fil de recherche, qui le rend en se terminant.
    searcher: Option<Searcher>,
    /// Ordre d'arrêt du moteur de recherche.
    stop: Arc<AtomicBool>,
    search: Option<RunningSearch>,
}

impl<W: Write + Send + 'static> UciEngine<W> {
    pub fn new(out: W) -> UciEngine<W> {
        let searcher = Searcher::with_hash_mb(DEFAULT_HASH_MB);
        UciEngine {
            out: Arc::new(Mutex::new(out)),
            board: Board::startpos(),
            move_overhead: Duration::from_millis(DEFAULT_MOVE_OVERHEAD),
            hash_mb: DEFAULT_HASH_MB,
            applied_hash_mb: DEFAULT_HASH_MB,
            clear_hash_pending: false,
            threads: 1,
            multipv: 1,
            skill_level: MAX_LEVEL,
            limit_strength: false,
            uci_elo: MIN_ELO,
            use_nnue: true,
            tablebases: None,
            syzygy: SyzygySettings::default(),
            own_book: false,
            book: None,
            rng: Rng::new(clock_seed()),
            stop: searcher.stop_flag(),
            searcher: Some(searcher),
            search: None,
        }
    }

    /// Traite une ligne de commande. Renvoie `false` après `quit`.
    pub fn handle(&mut self, line: &str) -> bool {
        let line = line.trim();
        let (command, args) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(command, args)| (command, args.trim()));
        match command {
            "uci" => self.cmd_uci(),
            "isready" => self.send("readyok"),
            "setoption" => self.cmd_setoption(args),
            "ucinewgame" => {
                self.stop_search();
                self.board = Board::startpos();
                self.clear_hash_pending = true;
                self.apply_pending_options();
            }
            "position" => self.cmd_position(args),
            "go" => self.cmd_go(args),
            "stop" => self.stop_search(),
            "quit" => {
                self.stop_search();
                return false;
            }
            "d" => self.send(&self.board.to_string()),
            "debug" | "register" | "ponderhit" | "" => {}
            other => self.send(&format!("info string unknown command: {other}")),
        }
        true
    }

    /// Attend la fin de la recherche en cours, sauf si elle est infinie :
    /// elle est alors arrêtée. Dans les deux cas, son coup est donné.
    pub fn finish(&mut self) {
        if let Some(search) = self.search.take() {
            if search.infinite {
                self.stop.store(true, Ordering::SeqCst);
            }
            self.join(search);
        }
    }

    fn send(&self, line: &str) {
        send(&self.out, line);
    }

    fn cmd_uci(&self) {
        self.send(&format!("id name {ENGINE_NAME} {ENGINE_VERSION}"));
        self.send(&format!("id author {ENGINE_AUTHOR}"));
        self.send(&format!(
            "option name Hash type spin default {DEFAULT_HASH_MB} min 1 max {MAX_HASH_MB}"
        ));
        self.send("option name Clear Hash type button");
        self.send(&format!(
            "option name Threads type spin default 1 min 1 max {MAX_THREADS}"
        ));
        self.send(&format!(
            "option name MultiPV type spin default 1 min 1 max {MAX_MULTIPV}"
        ));
        self.send(&format!(
            "option name Skill Level type spin default {MAX_LEVEL} min 0 max {MAX_LEVEL}"
        ));
        self.send("option name UCI_LimitStrength type check default false");
        self.send(&format!(
            "option name UCI_Elo type spin default {MIN_ELO} min {MIN_ELO} max {MAX_ELO}"
        ));
        self.send(&format!(
            "option name Move Overhead type spin default {DEFAULT_MOVE_OVERHEAD} min 0 max {MAX_MOVE_OVERHEAD}"
        ));
        self.send("option name Use NNUE type check default true");
        self.send("option name OwnBook type check default false");
        self.send("option name Book File type string default <empty>");
        self.send("option name SyzygyPath type string default <empty>");
        let defaults = SyzygySettings::default();
        self.send(&format!(
            "option name SyzygyProbeDepth type spin default {} min 1 max {MAX_SYZYGY_PROBE_DEPTH}",
            defaults.probe_depth
        ));
        self.send(&format!(
            "option name Syzygy50MoveRule type check default {}",
            defaults.rule50
        ));
        self.send(&format!(
            "option name SyzygyProbeLimit type spin default {} min 0 max {MAX_SYZYGY_PROBE_LIMIT}",
            defaults.probe_limit
        ));
        // Réglage automatique : les paramètres de la recherche.
        #[cfg(feature = "tune")]
        for param in crate::search::params::PARAMS {
            self.send(&param.uci_option());
        }
        self.send("uciok");
    }

    /// `setoption name <nom> [value <valeur>]` ; le nom peut contenir des
    /// espaces et ne tient pas compte de la casse.
    fn cmd_setoption(&mut self, args: &str) {
        let Some(rest) = args.strip_prefix("name") else {
            self.send("info string expected: setoption name <name> [value <value>]");
            return;
        };
        // Une valeur vide (« value » en fin de ligne) est une chaîne vide.
        let (name, value) = match rest.split_once(" value ") {
            Some((name, value)) => (name.trim(), Some(value.trim())),
            None => match rest.strip_suffix(" value") {
                Some(name) => (name.trim(), Some("")),
                None => (rest.trim(), None),
            },
        };
        if name.eq_ignore_ascii_case("Move Overhead") {
            match value.and_then(|value| value.parse::<u64>().ok()) {
                Some(millis) if millis <= MAX_MOVE_OVERHEAD => {
                    self.move_overhead = Duration::from_millis(millis);
                }
                _ => self.send(&format!(
                    "info string invalid value for Move Overhead (0 to {MAX_MOVE_OVERHEAD} ms)"
                )),
            }
        } else if name.eq_ignore_ascii_case("Hash") {
            match value.and_then(|value| value.parse::<usize>().ok()) {
                Some(mb) if (1..=MAX_HASH_MB).contains(&mb) => {
                    self.hash_mb = mb;
                    self.apply_pending_options();
                }
                _ => self.send(&format!(
                    "info string invalid value for Hash (1 to {MAX_HASH_MB} MB)"
                )),
            }
        } else if name.eq_ignore_ascii_case("Clear Hash") {
            self.clear_hash_pending = true;
            self.apply_pending_options();
        } else if name.eq_ignore_ascii_case("Threads") {
            match value.and_then(|value| value.parse::<usize>().ok()) {
                Some(threads) if (1..=MAX_THREADS).contains(&threads) => {
                    self.threads = threads;
                    self.apply_pending_options();
                }
                _ => self.send(&format!(
                    "info string invalid value for Threads (1 to {MAX_THREADS})"
                )),
            }
        } else if name.eq_ignore_ascii_case("MultiPV") {
            match value.and_then(|value| value.parse::<usize>().ok()) {
                Some(lines) if (1..=MAX_MULTIPV).contains(&lines) => self.multipv = lines,
                _ => self.send(&format!(
                    "info string invalid value for MultiPV (1 to {MAX_MULTIPV})"
                )),
            }
        } else if name.eq_ignore_ascii_case("Skill Level") {
            match value.and_then(|value| value.parse::<u32>().ok()) {
                Some(level) if level <= MAX_LEVEL => self.skill_level = level,
                _ => self.send(&format!(
                    "info string invalid value for Skill Level (0 to {MAX_LEVEL})"
                )),
            }
        } else if name.eq_ignore_ascii_case("UCI_LimitStrength") {
            match value.map(str::to_ascii_lowercase).as_deref() {
                Some("true") => self.limit_strength = true,
                Some("false") => self.limit_strength = false,
                _ => self.send("info string invalid value for UCI_LimitStrength (true or false)"),
            }
        } else if name.eq_ignore_ascii_case("UCI_Elo") {
            match value.and_then(|value| value.parse::<u32>().ok()) {
                Some(elo) if (MIN_ELO..=MAX_ELO).contains(&elo) => self.uci_elo = elo,
                _ => self.send(&format!(
                    "info string invalid value for UCI_Elo ({MIN_ELO} to {MAX_ELO})"
                )),
            }
        } else if name.eq_ignore_ascii_case("Use NNUE") {
            match value.map(str::to_ascii_lowercase).as_deref() {
                Some("true") => self.use_nnue = true,
                Some("false") => self.use_nnue = false,
                _ => {
                    self.send("info string invalid value for Use NNUE (true or false)");
                    return;
                }
            }
            self.apply_pending_options();
        } else if name.eq_ignore_ascii_case("OwnBook") {
            match value.map(str::to_ascii_lowercase).as_deref() {
                Some("true") => self.own_book = true,
                Some("false") => self.own_book = false,
                _ => self.send("info string invalid value for OwnBook (true or false)"),
            }
        } else if name.eq_ignore_ascii_case("Book File") {
            self.set_book_file(value.unwrap_or(""));
        } else if name.eq_ignore_ascii_case("SyzygyPath") {
            self.set_syzygy_path(value.unwrap_or(""));
            self.apply_pending_options();
        } else if name.eq_ignore_ascii_case("SyzygyProbeDepth") {
            match value.and_then(|value| value.parse::<u32>().ok()) {
                Some(depth) if (1..=MAX_SYZYGY_PROBE_DEPTH).contains(&depth) => {
                    self.syzygy.probe_depth = depth;
                    self.apply_pending_options();
                }
                _ => self.send(&format!(
                    "info string invalid value for SyzygyProbeDepth (1 to {MAX_SYZYGY_PROBE_DEPTH})"
                )),
            }
        } else if name.eq_ignore_ascii_case("Syzygy50MoveRule") {
            match value.map(str::to_ascii_lowercase).as_deref() {
                Some("true") => self.syzygy.rule50 = true,
                Some("false") => self.syzygy.rule50 = false,
                _ => {
                    self.send("info string invalid value for Syzygy50MoveRule (true or false)");
                    return;
                }
            }
            self.apply_pending_options();
        } else if name.eq_ignore_ascii_case("SyzygyProbeLimit") {
            match value.and_then(|value| value.parse::<usize>().ok()) {
                Some(limit) if limit <= MAX_SYZYGY_PROBE_LIMIT => {
                    self.syzygy.probe_limit = limit;
                    self.apply_pending_options();
                }
                _ => self.send(&format!(
                    "info string invalid value for SyzygyProbeLimit (0 to {MAX_SYZYGY_PROBE_LIMIT})"
                )),
            }
        } else {
            #[cfg(feature = "tune")]
            if let Some(param) = crate::search::params::find(name) {
                match value.and_then(|value| value.parse::<i32>().ok()) {
                    Some(value) => param.set(value),
                    None => self.send(&format!(
                        "info string invalid value for {} ({} to {})",
                        param.name, param.min, param.max
                    )),
                }
                return;
            }
            self.send(&format!("info string unknown option: {name}"));
        }
    }

    /// Option `Book File` : un livre au format Polyglot remplace le livre
    /// intégré. Vide, ou `<empty>` : le livre intégré. Un fichier illisible
    /// est signalé, et le livre intégré reste en place.
    fn set_book_file(&mut self, path: &str) {
        self.book = None;
        if path.is_empty() || path == "<empty>" {
            return;
        }
        match Book::open(Path::new(path)) {
            Ok(book) => {
                self.send(&format!(
                    "info string Book File {path}: {} entries",
                    book.len()
                ));
                self.book = Some(book);
            }
            Err(err) => self.send(&format!("info string cannot read the book: {err}")),
        }
    }

    /// Option `SyzygyPath` : ouvre les tables des dossiers donnés, décode
    /// leurs en-têtes (une recherche n'aura ainsi jamais de fichier à ouvrir)
    /// et dit combien il y en a, après les fichiers écartés. Vide, ou
    /// `<empty>` comme l'envoient certaines interfaces : aucune table.
    fn set_syzygy_path(&mut self, path: &str) {
        if path.is_empty() || path == "<empty>" {
            self.tablebases = None;
            return;
        }
        let tablebases = Tablebases::open(path);
        for err in tablebases.errors() {
            self.send(&format!("info string syzygy: {err}"));
        }
        if tablebases.wdl_files() == 0 {
            self.send(&format!("info string no tablebase files found in {path}"));
            self.tablebases = None;
            return;
        }
        self.send(&format!(
            "info string Found {} WDL and {} DTZ tablebase files (up to {} pieces)",
            tablebases.wdl_files(),
            tablebases.dtz_files(),
            tablebases.max_pieces()
        ));
        self.tablebases = Some(Arc::new(tablebases));
    }

    /// Applique au moteur de recherche les options de la table de
    /// transposition, le nombre de fils, l'évaluation et les tables de
    /// finales. Pendant une recherche (ce que la norme UCI ne prévoit pas),
    /// elles attendent qu'elle se termine.
    fn apply_pending_options(&mut self) {
        let Some(searcher) = self.searcher.as_mut() else {
            return;
        };
        searcher.set_threads(self.threads);
        searcher.set_tablebases(self.tablebases.clone());
        searcher.set_syzygy_settings(self.syzygy);
        searcher.set_evaluator(if self.use_nnue {
            Evaluator::embedded()
        } else {
            Evaluator::Classic
        });
        let mut error = None;
        if self.hash_mb != self.applied_hash_mb {
            match searcher.resize_hash(self.hash_mb) {
                Ok(()) => {
                    self.applied_hash_mb = self.hash_mb;
                    self.clear_hash_pending = false; // la table est neuve
                }
                Err(err) => {
                    self.hash_mb = self.applied_hash_mb;
                    error = Some(err);
                }
            }
        }
        if self.clear_hash_pending {
            searcher.clear();
            self.clear_hash_pending = false;
        }
        if let Some(err) = error {
            self.send(&format!("info string {err}"));
        }
    }

    /// `position (startpos | fen <fen>) [moves <coup>...]`. Une FEN invalide
    /// laisse la position inchangée ; un coup illégal est signalé, et la
    /// position s'arrête au coup précédent.
    fn cmd_position(&mut self, args: &str) {
        let tokens: Vec<&str> = args.split_whitespace().collect();
        let split = tokens
            .iter()
            .position(|&token| token == "moves")
            .unwrap_or(tokens.len());
        let (setup, moves) = (&tokens[..split], tokens.get(split + 1..).unwrap_or(&[]));

        let mut board = match setup {
            ["startpos"] => Board::startpos(),
            ["fen", fen @ ..] => match Board::from_fen(&fen.join(" ")) {
                Ok(board) => board,
                Err(err) => {
                    self.send(&format!("info string invalid FEN: {err}"));
                    return;
                }
            },
            _ => {
                self.send("info string expected: position (startpos | fen <fen>) [moves ...]");
                return;
            }
        };
        for &text in moves {
            match board.parse_uci_move(text) {
                Some(mv) => board.make_move(mv),
                None => {
                    self.send(&format!(
                        "info string illegal move '{text}' in position {}: \
                         this move and the following ones are ignored",
                        board.to_fen()
                    ));
                    break;
                }
            }
        }
        self.board = board;
    }

    /// `go` : lance la recherche dans un fil d'exécution à part.
    fn cmd_go(&mut self, args: &str) {
        let go = match GoCommand::parse(args) {
            Ok(go) => go,
            Err(err) => {
                self.send(&format!("info string {err}"));
                return;
            }
        };
        // Une recherche précédente non arrêtée donne son coup d'abord.
        self.stop_search();

        // Un coup de partie se prend dans le livre, tant que la position y
        // figure.
        if self.own_book && go.wants_a_game_move() {
            let book = match &self.book {
                Some(book) => book,
                None => Book::builtin(),
            };
            if let Some(mv) = book.pick(&self.board, &mut self.rng) {
                self.send(&format!("info string book move {mv}"));
                self.send(&format!("bestmove {mv}"));
                return;
            }
        }

        // Un niveau de force bride la recherche, puis tire le coup au sort
        // parmi ses variantes ; les lignes `info` n'en montrent pas plus que
        // l'option MultiPV n'en demande.
        let skill = self.skill();
        let mut limits = self.limits(&go);
        skill.restrict(&mut limits);
        let shown = self.multipv;
        let mut rng = Rng::new(self.rng.next_u64());
        let infinite = go.infinite || go.is_unlimited();
        let mut searcher = self.searcher.take().expect("moteur de recherche au repos");
        let mut board = self.board.clone();
        let out = Arc::clone(&self.out);
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::SeqCst);

        let handle = thread::Builder::new()
            .name("search".to_string())
            .spawn(move || {
                let result = searcher.think(&mut board, &limits, |result| {
                    for line in info_lines(result, shown) {
                        send(&out, &line);
                    }
                });
                let mv = skill.pick(&result, &mut rng);
                // En recherche infinie, le coup ne doit être donné qu'après
                // `stop`, même si la recherche s'est terminée avant (mat).
                while infinite && !stop.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(1));
                }
                send(&out, &bestmove_line(mv));
                searcher
            })
            .expect("création du fil de recherche");
        self.search = Some(RunningSearch { handle, infinite });
    }

    /// Niveau de force demandé : d'après `UCI_Elo` si `UCI_LimitStrength`
    /// est coché, sinon `Skill Level`.
    fn skill(&self) -> Skill {
        if self.limit_strength {
            Skill::from_elo(self.uci_elo)
        } else {
            Skill::level(self.skill_level)
        }
    }

    /// Traduit les paramètres de `go` en limites de recherche.
    fn limits(&self, go: &GoCommand) -> Limits {
        let mut limits = Limits {
            depth: go.depth,
            nodes: go.nodes,
            multipv: self.multipv,
            ..Limits::default()
        };
        if let Some(mate) = go.mate {
            // Un mat en n coups se joue en 2n - 1 demi-coups.
            let plies = mate.clamp(1, (MAX_DEPTH + 1) / 2) * 2 - 1;
            limits.depth = Some(limits.depth.map_or(plies, |depth| depth.min(plies)));
        }

        let (time, increment) = match self.board.side_to_move() {
            Color::White => (go.white_time, go.white_increment),
            Color::Black => (go.black_time, go.black_increment),
        };
        let clock = time.map(|time| {
            clock_budget(
                time,
                increment.unwrap_or_default(),
                go.moves_to_go,
                self.move_overhead,
            )
        });
        let fixed = go
            .move_time
            .map(|move_time| movetime_budget(move_time, self.move_overhead));
        let budget = match (clock, fixed) {
            (Some(clock), Some(fixed)) => Some(clock.min(fixed)),
            (clock, fixed) => clock.or(fixed),
        };
        limits.soft_time = budget.map(|budget| budget.soft);
        limits.hard_time = budget.map(|budget| budget.hard);
        limits.adaptive_time = budget.is_some_and(|budget| budget.adaptive);

        for text in &go.search_moves {
            match self.board.parse_uci_move(text) {
                Some(mv) => limits.search_moves.push(mv),
                None => self.send(&format!(
                    "info string searchmoves: illegal move '{text}' ignored"
                )),
            }
        }
        limits
    }

    /// Arrête la recherche en cours, s'il y en a une, et attend son coup.
    fn stop_search(&mut self) {
        if let Some(search) = self.search.take() {
            self.stop.store(true, Ordering::SeqCst);
            self.join(search);
        }
    }

    /// Attend la fin du fil de recherche et récupère le moteur de recherche.
    fn join(&mut self, search: RunningSearch) {
        let searcher = match search.handle.join() {
            Ok(searcher) => searcher,
            Err(_) => {
                // Le fil a paniqué (impossible en version optimisée, où une
                // panique arrête le programme) : on repart d'un moteur neuf.
                let searcher = Searcher::with_hash_mb(self.applied_hash_mb);
                self.stop = searcher.stop_flag();
                searcher
            }
        };
        self.searcher = Some(searcher);
        self.apply_pending_options();
    }
}

impl<W: Write + Send + 'static> Drop for UciEngine<W> {
    /// Un moteur détruit n'abandonne pas de fil de recherche derrière lui.
    fn drop(&mut self) {
        self.stop_search();
    }
}

/// Ligne `bestmove` ; `bestmove (none)` s'il n'y a aucun coup légal.
fn bestmove_line(mv: Option<Move>) -> String {
    match mv {
        Some(mv) => format!("bestmove {mv}"),
        None => "bestmove (none)".to_string(),
    }
}

/// Lignes `info` d'un résultat, limitées aux `shown` premières variantes :
/// un niveau de force en cherche davantage que l'option MultiPV n'en
/// demande. Une seule : la ligne habituelle, sans rang de variante.
fn info_lines(result: &SearchResult, shown: usize) -> Vec<String> {
    if shown <= 1 {
        vec![result.uci_info()]
    } else {
        result.uci_infos().into_iter().take(shown).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Sortie partagée entre le moteur (et son fil de recherche) et le test.
    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl Write for Output {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Output {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }

        fn lines(&self) -> Vec<String> {
            self.text().lines().map(str::to_string).collect()
        }

        fn clear(&self) {
            self.0.lock().unwrap().clear();
        }
    }

    fn engine() -> (UciEngine<Output>, Output) {
        let output = Output::default();
        (UciEngine::new(output.clone()), output)
    }

    /// Envoie les commandes, attend la fin de la recherche et renvoie la
    /// sortie produite.
    fn run(commands: &[&str]) -> Vec<String> {
        let (mut engine, output) = engine();
        for command in commands {
            assert!(engine.handle(command), "{command}");
        }
        engine.finish();
        output.lines()
    }

    fn bestmove(lines: &[String]) -> String {
        let found: Vec<&String> = lines.iter().filter(|l| l.starts_with("bestmove")).collect();
        assert_eq!(found.len(), 1, "un seul bestmove attendu : {lines:#?}");
        found[0]["bestmove ".len()..].to_string()
    }

    fn fen_after(commands: &[&str]) -> String {
        let mut commands = commands.to_vec();
        commands.push("d");
        let lines = run(&commands);
        lines
            .iter()
            .find_map(|line| line.strip_prefix("FEN:  "))
            .expect("la commande d affiche la FEN")
            .to_string()
    }

    #[test]
    fn uci_identifies_the_engine_and_its_options() {
        let mut expected = vec![
            format!("id name Prime {ENGINE_VERSION}"),
            format!("id author {ENGINE_AUTHOR}"),
            "option name Hash type spin default 16 min 1 max 4096".to_string(),
            "option name Clear Hash type button".to_string(),
            "option name Threads type spin default 1 min 1 max 256".to_string(),
            "option name MultiPV type spin default 1 min 1 max 256".to_string(),
            "option name Skill Level type spin default 20 min 0 max 20".to_string(),
            "option name UCI_LimitStrength type check default false".to_string(),
            format!("option name UCI_Elo type spin default {MIN_ELO} min {MIN_ELO} max {MAX_ELO}"),
            "option name Move Overhead type spin default 30 min 0 max 5000".to_string(),
            "option name Use NNUE type check default true".to_string(),
            "option name OwnBook type check default false".to_string(),
            "option name Book File type string default <empty>".to_string(),
            "option name SyzygyPath type string default <empty>".to_string(),
            "option name SyzygyProbeDepth type spin default 1 min 1 max 100".to_string(),
            "option name Syzygy50MoveRule type check default true".to_string(),
            "option name SyzygyProbeLimit type spin default 7 min 0 max 7".to_string(),
        ];
        // Compilé pour le réglage, le moteur offre aussi les paramètres de la
        // recherche.
        #[cfg(feature = "tune")]
        expected.extend(
            crate::search::params::PARAMS
                .iter()
                .map(|param| param.uci_option()),
        );
        expected.push("uciok".to_string());
        assert_eq!(run(&["uci"]), expected);
    }

    #[test]
    fn isready_and_silent_commands() {
        assert_eq!(
            run(&["isready", "  ucinewgame  ", "", "debug on", "ponderhit"]),
            ["readyok"]
        );
        assert_eq!(run(&["foo bar"]), ["info string unknown command: foo"]);
        let (mut engine, _) = engine();
        assert!(!engine.handle("quit"));
    }

    #[test]
    fn position_startpos_and_fen_with_moves() {
        assert_eq!(
            fen_after(&["position startpos moves e2e4 e7e5 g1f3"]),
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
        );
        assert_eq!(
            fen_after(&["position fen 4k3/8/8/8/8/8/4P3/4K3 w - - 0 1 moves e2e4 e8d7"]),
            "8/3k4/8/8/4P3/8/8/4K3 w - - 1 2"
        );
        // Une nouvelle partie revient à la position initiale.
        assert_eq!(
            fen_after(&["position startpos moves e2e4", "ucinewgame"]),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
        );
    }

    #[test]
    fn position_errors_are_reported() {
        // Coup illégal : la position s'arrête au coup précédent.
        let lines = run(&["position startpos moves e2e4 e2e4 e7e5", "d"]);
        assert!(
            lines[0].starts_with("info string illegal move 'e2e4'"),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line
                    == "FEN:  rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1")
        );
        // FEN invalide : la position ne change pas.
        let lines = run(&[
            "position startpos moves d2d4",
            "position fen 8/8/8 w - - 0 1",
            "d",
        ]);
        assert!(lines[0].starts_with("info string invalid FEN"), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("3P4/8/PPP1PPPP")));
        let lines = run(&["position"]);
        assert!(lines[0].starts_with("info string expected"), "{lines:?}");
    }

    #[test]
    fn go_depth_reports_every_depth_then_the_best_move() {
        let lines = run(&["position startpos", "go depth 4"]);
        for depth in 1..=4 {
            let prefix = format!("info depth {depth} seldepth ");
            assert!(
                lines.iter().any(|line| line.starts_with(&prefix)),
                "{lines:#?}"
            );
        }
        assert!(!lines.iter().any(|line| line.starts_with("info depth 5")));
        let mv = bestmove(&lines);
        assert!(Board::startpos().parse_uci_move(&mv).is_some(), "{mv}");
        // Le meilleur coup est le premier coup de la dernière variante.
        let last_info = lines.iter().rev().find(|l| l.starts_with("info")).unwrap();
        assert!(last_info.contains(&format!(" pv {mv}")), "{last_info}");
    }

    #[test]
    fn multipv_reports_every_line() {
        let lines = run(&[
            "setoption name MultiPV value 3",
            "position startpos moves e2e4",
            "go depth 4",
        ]);
        // Trois variantes par profondeur, rangées, de premiers coups différents.
        for depth in 1..=4 {
            let infos: Vec<&String> = lines
                .iter()
                .filter(|line| line.starts_with(&format!("info depth {depth} ")))
                .collect();
            assert_eq!(infos.len(), 3, "{lines:#?}");
            let mut firsts = Vec::new();
            for (index, info) in infos.iter().enumerate() {
                assert!(
                    info.contains(&format!(" multipv {} score ", index + 1)),
                    "{info}"
                );
                let first = info.split(" pv ").nth(1).unwrap().split(' ').next();
                firsts.push(first.unwrap().to_string());
            }
            firsts.sort();
            firsts.dedup();
            assert_eq!(firsts.len(), 3, "{infos:#?}");
        }
        // Le coup joué est celui de la première variante.
        let mv = bestmove(&lines);
        let best = lines
            .iter()
            .rev()
            .find(|line| line.contains(" multipv 1 "))
            .unwrap();
        assert!(best.contains(&format!(" pv {mv}")), "{best}");
    }

    #[test]
    fn setoption_multipv() {
        let (mut engine, output) = engine();
        engine.handle("setoption name MultiPV value 5");
        assert_eq!(engine.multipv, 5);
        engine.handle("setoption name multipv value 256");
        assert_eq!(engine.multipv, 256);
        assert!(output.text().is_empty());
        for bad in ["0", "257", "two"] {
            engine.handle(&format!("setoption name MultiPV value {bad}"));
        }
        assert_eq!(engine.multipv, 256);
        assert_eq!(
            output.lines(),
            vec!["info string invalid value for MultiPV (1 to 256)"; 3]
        );
    }

    #[test]
    fn setoption_strength() {
        let (mut engine, output) = engine();
        assert_eq!(engine.skill(), Skill::full());
        engine.handle("setoption name Skill Level value 7");
        assert_eq!(engine.skill(), Skill::level(7));
        // UCI_Elo ne compte qu'avec UCI_LimitStrength.
        engine.handle(&format!("setoption name UCI_Elo value {MAX_ELO}"));
        assert_eq!(engine.skill(), Skill::level(7));
        engine.handle("setoption name UCI_LimitStrength value true");
        assert_eq!(engine.skill(), Skill::from_elo(MAX_ELO));
        engine.handle("setoption name uci_limitstrength value false");
        assert_eq!(engine.skill(), Skill::level(7));
        assert!(output.text().is_empty());
        engine.handle("setoption name Skill Level value 21");
        engine.handle(&format!("setoption name UCI_Elo value {}", MIN_ELO - 1));
        engine.handle("setoption name UCI_LimitStrength value yes");
        assert_eq!(
            output.lines(),
            [
                "info string invalid value for Skill Level (0 to 20)".to_string(),
                format!("info string invalid value for UCI_Elo ({MIN_ELO} to {MAX_ELO})"),
                "info string invalid value for UCI_LimitStrength (true or false)".to_string(),
            ]
        );
        assert_eq!(engine.skill(), Skill::level(7));
    }

    #[test]
    fn a_weak_level_searches_little_and_shows_one_line() {
        // Niveau 0 : une profondeur, quatorze candidats cherchés, mais une
        // seule ligne `info` affichée (MultiPV vaut 1), et un coup légal.
        let lines = run(&[
            "setoption name Skill Level value 0",
            "position startpos moves e2e4 e7e5",
            "go depth 8",
        ]);
        let infos: Vec<&String> = lines.iter().filter(|l| l.starts_with("info")).collect();
        assert_eq!(infos.len(), 1, "{lines:#?}");
        assert!(infos[0].starts_with("info depth 1 "), "{}", infos[0]);
        assert!(!infos[0].contains("multipv"), "{}", infos[0]);
        let mut board = Board::startpos();
        for mv in ["e2e4", "e7e5"] {
            let mv = board.parse_uci_move(mv).unwrap();
            board.make_move(mv);
        }
        let mv = bestmove(&lines);
        assert!(board.parse_uci_move(&mv).is_some(), "{mv}");
        // Avec MultiPV 3 : trois lignes affichées sur les quatorze cherchées.
        let lines = run(&[
            "setoption name Skill Level value 0",
            "setoption name MultiPV value 3",
            "go depth 8",
        ]);
        let infos = lines.iter().filter(|l| l.starts_with("info")).count();
        assert_eq!(infos, 3, "{lines:#?}");
    }

    #[test]
    fn go_mate_stops_once_the_mate_is_found() {
        let lines = run(&["position fen k7/8/2K5/8/8/8/8/7R w - - 0 1", "go mate 2"]);
        assert!(
            lines.iter().any(|line| line.contains("score mate 2")),
            "{lines:#?}"
        );
        assert!(!lines.iter().any(|line| line.starts_with("info depth 4")));
        bestmove(&lines);
    }

    #[test]
    fn no_legal_move_gives_bestmove_none() {
        let lines = run(&[
            "position fen rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            "go depth 3",
        ]);
        assert!(
            lines.iter().any(|line| line.contains("score mate 0")),
            "{lines:#?}"
        );
        assert_eq!(bestmove(&lines), "(none)");
    }

    #[test]
    fn searchmoves_restricts_the_root() {
        let lines = run(&["position startpos", "go depth 2 searchmoves a2a3 h2h4"]);
        let mv = bestmove(&lines);
        assert!(mv == "a2a3" || mv == "h2h4", "{mv}");
        // Coups illégaux : signalés, et tous les coups sont examinés.
        let lines = run(&["position startpos", "go depth 1 searchmoves e2e5"]);
        assert!(lines[0].contains("illegal move 'e2e5'"), "{lines:?}");
        bestmove(&lines);
    }

    #[test]
    fn go_nodes_and_movetime_are_respected() {
        let lines = run(&["position startpos", "go nodes 5000"]);
        let last_info = lines.iter().rev().find(|l| l.starts_with("info")).unwrap();
        let nodes: u64 = last_info
            .split_whitespace()
            .skip_while(|&word| word != "nodes")
            .nth(1)
            .and_then(|n| n.parse().ok())
            .unwrap();
        assert!(nodes <= 5000, "{last_info}");
        bestmove(&lines);

        let start = Instant::now();
        let lines = run(&[
            "position fen r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "go movetime 300",
        ]);
        let elapsed = start.elapsed();
        bestmove(&lines);
        assert!(elapsed < Duration::from_millis(1_500), "{elapsed:?}");
    }

    #[test]
    fn go_with_a_clock_answers_in_time() {
        let start = Instant::now();
        let lines = run(&[
            "setoption name OwnBook value false",
            "position startpos moves e2e4",
            "go wtime 1000 btime 2000 winc 0 binc 0",
        ]);
        assert!(lines.iter().any(|line| line.starts_with("info depth")));
        let elapsed = start.elapsed();
        bestmove(&lines);
        // Noirs au trait : 2 s, soit environ 200 ms au plus pour ce coup.
        assert!(elapsed < Duration::from_millis(1_000), "{elapsed:?}");
    }

    #[test]
    fn infinite_search_waits_for_stop() {
        for go in ["go infinite", "go"] {
            let (mut engine, output) = engine();
            engine.handle("position fen k7/8/2K5/8/8/8/8/7R w - - 0 1");
            engine.handle(go);
            // Le mat est trouvé presque tout de suite, mais le coup n'est donné
            // qu'après `stop`. Pendant ce temps, le moteur reste réactif.
            thread::sleep(Duration::from_millis(100));
            engine.handle("isready");
            let lines = output.lines();
            assert!(lines.iter().any(|line| line == "readyok"));
            assert!(
                !lines.iter().any(|line| line.starts_with("bestmove")),
                "{go}"
            );
            engine.handle("stop");
            assert_eq!(bestmove(&output.lines()), "c6b6", "{go}");
        }
    }

    #[test]
    fn stop_interrupts_a_long_search() {
        let (mut engine, output) = engine();
        engine.handle("go infinite");
        thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        engine.handle("stop");
        assert!(start.elapsed() < Duration::from_millis(500));
        bestmove(&output.lines());
        // Le moteur est prêt pour une nouvelle recherche.
        output.clear();
        engine.handle("go depth 2");
        engine.finish();
        bestmove(&output.lines());
    }

    #[test]
    fn quit_stops_the_search() {
        let (mut engine, output) = engine();
        engine.handle("go infinite");
        assert!(!engine.handle("quit"));
        bestmove(&output.lines());
    }

    #[test]
    fn setoption_move_overhead() {
        let (mut engine, output) = engine();
        engine.handle("setoption name Move Overhead value 120");
        assert_eq!(engine.move_overhead, Duration::from_millis(120));
        engine.handle("setoption name move overhead value 0");
        assert_eq!(engine.move_overhead, Duration::ZERO);
        assert!(output.text().is_empty());

        engine.handle("setoption name Move Overhead value -5");
        engine.handle("setoption name Ponder value true");
        engine.handle("setoption Hash");
        assert_eq!(
            output.lines(),
            [
                "info string invalid value for Move Overhead (0 to 5000 ms)",
                "info string unknown option: Ponder",
                "info string expected: setoption name <name> [value <value>]",
            ]
        );
        assert_eq!(engine.move_overhead, Duration::ZERO);
    }

    fn hash_entries(engine: &UciEngine<Output>) -> usize {
        engine.searcher.as_ref().unwrap().hash_entries()
    }

    #[test]
    fn setoption_hash_resizes_and_clears_the_table() {
        let (mut engine, output) = engine();
        assert_eq!(hash_entries(&engine), 16 * 65_536);
        engine.handle("setoption name Hash value 1");
        assert_eq!(hash_entries(&engine), 65_536);
        engine.handle("setoption name Hash value 0");
        engine.handle("setoption name Hash value 9999");
        assert_eq!(output.lines().len(), 2);
        assert!(output.lines()[0].starts_with("info string invalid value for Hash"));
        assert_eq!(hash_entries(&engine), 65_536);

        // Une même recherche répétée coûte bien moins cher, sauf après
        // `Clear Hash` ou `ucinewgame`, qui vident la table. Pas trop peu
        // profonde : à la profondeur 5, la table ne fait presque rien gagner,
        // et selon le réseau la seconde recherche peut coûter autant.
        let nodes_of = |engine: &mut UciEngine<Output>| {
            output.clear();
            engine.handle("go depth 8");
            engine.finish();
            let lines = output.lines();
            let last_info = lines.iter().rev().find(|l| l.starts_with("info")).unwrap();
            last_info
                .split_whitespace()
                .skip_while(|&word| word != "nodes")
                .nth(1)
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap()
        };
        let first = nodes_of(&mut engine);
        assert!(nodes_of(&mut engine) < first);
        engine.handle("setoption name Clear Hash");
        assert_eq!(nodes_of(&mut engine), first);
        assert!(nodes_of(&mut engine) < first);
        engine.handle("ucinewgame");
        assert_eq!(nodes_of(&mut engine), first);
    }

    #[test]
    fn hash_options_sent_during_a_search_wait_for_its_end() {
        let (mut engine, _) = engine();
        engine.handle("go infinite");
        engine.handle("setoption name Hash value 2");
        assert!(engine.searcher.is_none());
        engine.handle("stop");
        assert_eq!(hash_entries(&engine), 2 * 65_536);
    }

    fn threads(engine: &UciEngine<Output>) -> usize {
        engine.searcher.as_ref().unwrap().threads()
    }

    #[test]
    fn setoption_threads() {
        let (mut engine, output) = engine();
        assert_eq!(threads(&engine), 1);
        engine.handle("setoption name Threads value 4");
        assert_eq!(threads(&engine), 4);
        engine.handle("setoption name threads value 256");
        assert_eq!(threads(&engine), 256);
        assert!(output.text().is_empty());
        for bad in ["0", "257", "-1", "two"] {
            engine.handle(&format!("setoption name Threads value {bad}"));
        }
        engine.handle("setoption name Threads");
        assert_eq!(
            output.lines(),
            vec!["info string invalid value for Threads (1 to 256)"; 5]
        );
        assert_eq!(threads(&engine), 256);

        // Pendant une recherche, le changement attend qu'elle se termine.
        engine.handle("go infinite");
        engine.handle("setoption name Threads value 3");
        assert!(engine.searcher.is_none());
        engine.handle("stop");
        assert_eq!(threads(&engine), 3);
    }

    fn uses_nnue(engine: &UciEngine<Output>) -> bool {
        matches!(
            engine.searcher.as_ref().unwrap().evaluator(),
            Evaluator::Network(_)
        )
    }

    #[test]
    fn setoption_use_nnue() {
        let (mut engine, output) = engine();
        assert!(uses_nnue(&engine));
        engine.handle("setoption name Use NNUE value false");
        assert!(!uses_nnue(&engine));
        engine.handle("setoption name use nnue value TRUE");
        assert!(uses_nnue(&engine));
        assert!(output.text().is_empty());
        engine.handle("setoption name Use NNUE value maybe");
        engine.handle("setoption name Use NNUE");
        assert_eq!(
            output.lines(),
            vec!["info string invalid value for Use NNUE (true or false)"; 2]
        );
        assert!(uses_nnue(&engine));

        // Pendant une recherche, le changement attend qu'elle se termine.
        engine.handle("go infinite");
        engine.handle("setoption name Use NNUE value false");
        assert!(engine.searcher.is_none());
        engine.handle("stop");
        assert!(!uses_nnue(&engine));
        // L'évaluation classique cherche et donne son coup.
        output.clear();
        engine.handle("go depth 4");
        engine.finish();
        assert!(output.lines().last().unwrap().starts_with("bestmove "));
    }

    #[test]
    fn the_book_answers_game_moves_only() {
        let book_moves = |moves: &str| -> Vec<String> {
            let mut board = Board::startpos();
            for text in moves.split_whitespace() {
                board.make_move(board.parse_uci_move(text).unwrap());
            }
            let moves = Book::builtin().moves(&board);
            moves.iter().map(|(mv, _)| mv.to_string()).collect()
        };
        // Livre activé, coup de partie : le livre répond, sans chercher.
        let book_on = "setoption name OwnBook value true";
        for (position, moves) in [("startpos", ""), ("startpos moves e2e4 c7c5", "e2e4 c7c5")] {
            for go in ["go wtime 60000 btime 60000", "go movetime 1000"] {
                let lines = run(&[book_on, &format!("position {position}"), go]);
                let mv = bestmove(&lines);
                assert!(book_moves(moves).contains(&mv), "{position} {go} : {mv}");
                assert_eq!(lines[0], format!("info string book move {mv}"));
                assert!(!lines.iter().any(|line| line.starts_with("info depth")));
            }
        }
        // Analyse, ou livre désactivé (par défaut, ou explicitement) :
        // recherche.
        for commands in [
            [book_on, "position startpos", "go depth 3"],
            [
                book_on,
                "position startpos",
                "go wtime 60000 btime 60000 searchmoves a2a3",
            ],
            ["isready", "position startpos", "go movetime 50"],
            [
                book_on,
                "setoption name OwnBook value false",
                "go movetime 50",
            ],
        ] {
            let lines = run(&commands);
            assert!(
                lines.iter().any(|line| line.starts_with("info depth")),
                "{commands:?}"
            );
        }
        // Hors du livre : recherche.
        let lines = run(&[
            book_on,
            "position startpos moves a2a4 h7h5",
            "go movetime 50",
        ]);
        assert!(lines.iter().any(|line| line.starts_with("info depth")));
    }

    #[test]
    fn setoption_book() {
        let (mut engine, output) = engine();
        // Désactivé par défaut.
        assert!(!engine.own_book);
        engine.handle("setoption name ownbook value true");
        assert!(engine.own_book);
        engine.handle("setoption name OwnBook value FALSE");
        assert!(!engine.own_book);
        engine.handle("setoption name OwnBook value TRUE");
        assert!(engine.own_book);
        engine.handle("setoption name OwnBook value maybe");
        engine.handle("setoption name Book File value no-such-book.bin");
        let lines = output.lines();
        assert_eq!(
            lines[0],
            "info string invalid value for OwnBook (true or false)"
        );
        assert!(
            lines[1].starts_with("info string cannot read the book: "),
            "{lines:?}"
        );
        assert!(engine.book.is_none());

        // Un livre Polyglot remplace le livre intégré : ici, un livre qui ne
        // connaît que 1.d4.
        let path = std::env::temp_dir().join(format!("prime-test-book-{}.bin", std::process::id()));
        let lines = crate::book::parse_lines("d4 : 1. d4").unwrap();
        std::fs::write(&path, Book::from_lines(&lines).to_polyglot()).unwrap();
        output.clear();
        engine.handle(&format!(
            "setoption name Book File value {}",
            path.display()
        ));
        assert_eq!(
            output.lines(),
            [format!(
                "info string Book File {}: 1 entries",
                path.display()
            )]
        );
        output.clear();
        engine.handle("position startpos");
        engine.handle("go wtime 1000 btime 1000");
        engine.finish();
        assert_eq!(bestmove(&output.lines()), "d2d4");
        // Vide : retour au livre intégré.
        engine.handle("setoption name Book File value <empty>");
        assert!(engine.book.is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn setoption_syzygy() {
        let (mut engine, output) = engine();
        assert_eq!(engine.syzygy, SyzygySettings::default());
        engine.handle("setoption name SyzygyProbeDepth value 4");
        engine.handle("setoption name syzygy50moverule value FALSE");
        engine.handle("setoption name SyzygyProbeLimit value 5");
        let expected = SyzygySettings {
            probe_depth: 4,
            probe_limit: 5,
            rule50: false,
        };
        assert_eq!(engine.syzygy, expected);
        assert!(output.text().is_empty());
        for bad in [
            "SyzygyProbeDepth value 0",
            "SyzygyProbeDepth value 101",
            "Syzygy50MoveRule value yes",
            "SyzygyProbeLimit value 8",
            "SyzygyProbeLimit",
        ] {
            engine.handle(&format!("setoption name {bad}"));
        }
        assert_eq!(
            output.lines(),
            [
                "info string invalid value for SyzygyProbeDepth (1 to 100)",
                "info string invalid value for SyzygyProbeDepth (1 to 100)",
                "info string invalid value for Syzygy50MoveRule (true or false)",
                "info string invalid value for SyzygyProbeLimit (0 to 7)",
                "info string invalid value for SyzygyProbeLimit (0 to 7)",
            ]
        );
        assert_eq!(engine.syzygy, expected);

        // Un dossier sans tables est signalé ; un chemin vide (ou `<empty>`)
        // retire les tables sans rien dire.
        output.clear();
        engine.handle("setoption name SyzygyPath value no-such-folder");
        assert_eq!(
            output.lines(),
            ["info string no tablebase files found in no-such-folder"]
        );
        engine.handle("setoption name SyzygyPath value <empty>");
        engine.handle("setoption name SyzygyPath value");
        assert_eq!(output.lines().len(), 1);
        assert!(engine.tablebases.is_none());

        // Avec les tables (variable d'environnement `SYZYGY_PATH`), une
        // position de finale reçoit leur verdict.
        let Ok(path) = std::env::var("SYZYGY_PATH") else {
            return;
        };
        output.clear();
        engine.handle(&format!("setoption name SyzygyPath value {path}"));
        let found = output.lines();
        assert!(found[0].starts_with("info string Found "), "{found:?}");
        assert!(engine.tablebases.is_some());
        output.clear();
        engine.handle("position fen 8/8/8/4k3/8/8/8/R3K3 w - - 0 1");
        engine.handle("go depth 6");
        engine.finish();
        let lines = output.lines();
        let last_info = lines.iter().rev().find(|l| l.starts_with("info")).unwrap();
        assert!(last_info.contains(" score cp 20000 "), "{last_info}");
        assert!(last_info.contains(" tbhits "), "{last_info}");
    }

    #[test]
    fn several_threads_search_and_answer() {
        let (mut engine, output) = engine();
        engine.handle("setoption name Threads value 4");
        engine.handle("position startpos moves e2e4 e7e5");
        engine.handle("go depth 8");
        engine.finish();
        let lines = output.lines();
        let depths: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.strip_prefix("info depth "))
            .map(|rest| rest.split_whitespace().next().unwrap())
            .collect();
        assert_eq!(depths, ["1", "2", "3", "4", "5", "6", "7", "8"]);
        let mut board = Board::startpos();
        for mv in ["e2e4", "e7e5"] {
            board.make_move(board.parse_uci_move(mv).unwrap());
        }
        let best = bestmove(&lines);
        assert!(board.parse_uci_move(&best).is_some(), "{best}");

        // Arrêtée en pleine recherche, elle répond aussitôt.
        output.clear();
        engine.handle("go infinite");
        thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        engine.handle("stop");
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(bestmove(&output.lines()).len() >= 4);
    }

    #[test]
    fn go_parameters_are_parsed() {
        let go = GoCommand::parse(
            "wtime 300000 btime -20 winc 2000 binc 2000 movestogo 40 depth 6 nodes 5000 mate 3 movetime 1000",
        )
        .unwrap();
        assert_eq!(go.white_time, Some(Duration::from_secs(300)));
        assert_eq!(go.black_time, Some(Duration::ZERO));
        assert_eq!(go.white_increment, Some(Duration::from_secs(2)));
        assert_eq!(go.moves_to_go, Some(40));
        assert_eq!(go.depth, Some(6));
        assert_eq!(go.nodes, Some(5000));
        assert_eq!(go.mate, Some(3));
        assert_eq!(go.move_time, Some(Duration::from_secs(1)));
        assert!(!go.infinite && !go.is_unlimited());

        let go = GoCommand::parse("searchmoves e2e4 d2d4 infinite").unwrap();
        assert_eq!(go.search_moves, ["e2e4", "d2d4"]);
        assert!(go.infinite);
        assert!(GoCommand::parse("ponder").unwrap().is_unlimited());

        assert!(GoCommand::parse("depth").is_err());
        assert!(GoCommand::parse("depth x").is_err());
        assert!(GoCommand::parse("depht 5").is_err());
        assert_eq!(
            run(&["go depth"]),
            ["info string missing value after 'depth'"]
        );
    }
}
