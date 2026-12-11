//! Exécutable `prime`.
//!
//! Sans argument (ou avec `uci`), le moteur dialogue en UCI sur l'entrée et la
//! sortie standard. Les autres commandes servent au développement : recherche
//! et évaluation d'une position, perft détaillé (« divide »), suite de
//! positions de référence, benchmark, positions d'ouverture pour les tournois,
//! génération des données d'entraînement et entraînement du réseau.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::thread;
use std::time::{Duration, Instant};

use prime::board::Board;
use prime::book::{self, Book};
use prime::eval::{
    evaluate, evaluate_detailed, with_endgame_knowledge, Score, MAX_PHASE, SCALE_NORMAL,
};
use prime::nnue::data::{read_records, Outcome};
use prime::nnue::datagen::{self, DatagenReport, DatagenSettings};
use prime::nnue::train::{self, EpochReport, TrainSettings};
use prime::nnue::{self, HIDDEN};
use prime::openings::{OpeningSettings, Openings};
use prime::perft::{divide, perft, REFERENCE_POSITIONS};
use prime::search::{Evaluator, Limits, Searcher, UciScore, MAX_DEPTH, MAX_THREADS};
use prime::syzygy::Tablebases;
use prime::types::Color;
use prime::{san, uci, ENGINE_NAME, ENGINE_VERSION};

const USAGE: &str = "\
Usage:
  prime                        start in UCI mode (default)
  prime search <depth> [<fen> | startpos] [moves <move>...]
                               search the position to a fixed depth (alpha-beta)
  prime eval [<fen> | startpos] [moves <move>...]
                               static evaluation: classic terms, then the network
  prime perft <depth> [<fen> | startpos] [moves <move>...]
                               perft with the node count of each move (divide)
  prime perft-suite            check the Chess Programming Wiki reference positions
  prime bench [perft | search [<threads>]]
                               speed benchmarks (both by default, one thread)
  prime openings <count> [<seed>]
                               balanced opening positions (EPD) for tournaments
  prime datagen <positions> <file> [--threads <n>] [--nodes <n>] [--seed <n>] [--classic]
                               training positions from games of Prime against itself
  prime train <data> <network> [--epochs <n>] [--batch <n>] [--lr <x>] [--wdl <x>]
              [--threads <n>] [--seed <n>]
                               train a network on generated positions
  prime syzygy <folder> [<fen> | startpos] [moves <move>...]
                               endgame tablebase result and distance to zeroing,
                               then every move ranked by the tables
  prime book [--file <book.bin>] [<fen> | startpos] [moves <move>...]
                               moves of the built-in opening book (or of a
                               Polyglot book) in the position
  prime book export <file>     write the built-in book as a Polyglot book
  prime book verify [--depth <n>] [--threads <n>] [--margin <cp>] [--ends]
                               search every move of the built-in book and report
                               those clearly worse than the search's choice
                               (--ends: only score the position ending each line)
  prime help                   show this help
  prime version                show the version

Examples:
  prime search 5 startpos moves e2e4 e7e5
  prime perft 4 \"r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1\" moves e1g1
  prime datagen 10000000 data/selfplay.bin --classic
  prime train data/selfplay.bin nets/prime.nnue --epochs 30";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(String::as_str) {
        None | Some("uci") => match uci::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
        Some("search") => cmd_search(rest),
        Some("eval") => cmd_eval(rest),
        Some("perft") => cmd_perft(rest),
        Some("perft-suite") => cmd_perft_suite(),
        Some("bench") => cmd_bench(rest),
        Some("openings") => cmd_openings(rest),
        Some("datagen") => cmd_datagen(rest),
        Some("train") => cmd_train(rest),
        Some("syzygy") => cmd_syzygy(rest),
        Some("book") => cmd_book(rest),
        // Réglage automatique : les paramètres de la recherche au format
        // d'OpenBench, pour tournament/spsa.mjs.
        #[cfg(feature = "tune")]
        Some("spsa") => {
            for param in prime::search::params::PARAMS {
                println!("{}", param.spsa_line());
            }
            ExitCode::SUCCESS
        }
        Some("help" | "--help" | "-h") => {
            println!("{ENGINE_NAME} {ENGINE_VERSION}\n\n{USAGE}");
            ExitCode::SUCCESS
        }
        Some("version" | "--version" | "-V") => {
            println!("{ENGINE_NAME} {ENGINE_VERSION}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("error: unknown command '{other}'\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `prime search <depth> [<fen> | startpos] [moves <move>...]` : recherche
/// jusqu'à une profondeur donnée. Le résultat est affiché comme le ferait un
/// moteur UCI (une ligne `info` par profondeur, puis `bestmove ...`).
fn cmd_search(args: &[String]) -> ExitCode {
    let depth = args.first().and_then(|arg| arg.parse::<u32>().ok());
    let Some(depth) = depth.filter(|depth| (1..=MAX_DEPTH).contains(depth)) else {
        eprintln!("usage: prime search <depth 1-{MAX_DEPTH}> [<fen> | startpos] [moves <move>...]");
        return ExitCode::from(2);
    };
    let mut board = match position_from_args(&args[1..]) {
        Ok(board) => board,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    prime::init();
    println!("{board}\n");

    let limits = Limits {
        depth: Some(depth),
        ..Limits::default()
    };
    let result = Searcher::new().think(&mut board, &limits, |result| {
        println!("{}", result.uci_info());
    });
    match result.best_move {
        Some(mv) => println!("bestmove {mv}"),
        None => println!("bestmove (none)"),
    }
    ExitCode::SUCCESS
}

/// `prime eval [<fen> | startpos] [moves <move>...]` : évaluation statique,
/// terme par terme.
fn cmd_eval(args: &[String]) -> ExitCode {
    let board = match position_from_args(args) {
        Ok(board) => board,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    println!("{board}\n");

    let detail = evaluate_detailed(&board);
    let terms = [
        ("Material", Score::new(detail.material, detail.material)),
        ("Piece-square tables", detail.psqt),
        ("Pawn structure", detail.pawn_structure),
        ("Passed pawns", detail.passed_pawns),
        ("Mobility", detail.mobility),
        ("Pieces", detail.pieces),
        ("King safety", detail.king_safety),
        ("Total", detail.total()),
    ];
    println!(
        "{:<22}{:>11}{:>9}",
        "White - black", "middlegame", "endgame"
    );
    for (name, score) in terms {
        println!("{name:<22}{:>+11}{:>+9}", score.mg, score.eg);
    }
    println!();
    println!(
        "Game phase:            {}/{MAX_PHASE} ({MAX_PHASE} = middlegame, 0 = endgame)",
        detail.phase
    );
    println!("Endgame scale:         {}/{SCALE_NORMAL}", detail.scale);
    println!("Mop-up:                {:+}", detail.mop_up);
    println!("Evaluation (white):    {:+} cp", detail.value);
    println!("Evaluation (to move):  {:+} cp", evaluate(&board));
    println!();
    let network = nnue::evaluate(&board);
    println!("Network (to move):     {network:+} cp");
    println!(
        "Network + endgame:     {:+} cp",
        with_endgame_knowledge(&board, || network)
    );
    ExitCode::SUCCESS
}

/// `prime syzygy <dossier> [<fen> | startpos] [moves <move>...]` : ce que les
/// tables de finales disent de la position, puis de chaque coup (la distance
/// d'un coup est celle de la position qui suit, du point de vue de
/// l'adversaire, comme sur le serveur de tables de lichess).
fn cmd_syzygy(args: &[String]) -> ExitCode {
    let Some(folder) = args.first() else {
        eprintln!("usage: prime syzygy <folder> [<fen> | startpos] [moves <move>...]");
        return ExitCode::from(2);
    };
    let mut board = match position_from_args(&args[1..]) {
        Ok(board) => board,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    let tables = Tablebases::open(folder);
    for err in tables.errors() {
        eprintln!("warning: {err}");
    }
    println!("{board}\n");
    println!(
        "Tables: {} WDL, {} DTZ, up to {} pieces",
        tables.wdl_files(),
        tables.dtz_files(),
        tables.max_pieces()
    );
    let Some(wdl) = tables.probe_wdl(&mut board) else {
        println!("Position not covered by the tables");
        return ExitCode::SUCCESS;
    };
    println!("Result (side to move): {}", wdl.name());
    match tables.probe_dtz(&mut board) {
        Some(dtz) => println!("Distance to zeroing: {dtz} plies"),
        None => println!("Distance to zeroing: no DTZ table"),
    }
    let moves: Vec<_> = board.legal_moves().iter().copied().collect();
    if let Some((ranked, by_dtz)) = tables.rank_root_moves(&mut board, &moves, true) {
        println!(
            "\nMoves, best first (ranked by {}):",
            if by_dtz { "DTZ" } else { "WDL" }
        );
        let mut rows: Vec<_> = ranked
            .into_iter()
            .map(|ranked| {
                board.make_move(ranked.mv);
                let wdl = tables.probe_wdl(&mut board);
                let dtz = tables.probe_dtz(&mut board);
                board.unmake_move(ranked.mv);
                (ranked, wdl, dtz)
            })
            .collect();
        // À rang égal (tous les gains sûrs, par exemple), la remise à zéro la
        // plus proche d'abord : la plus grande distance vue de l'adversaire.
        rows.sort_by_key(|(ranked, _, dtz)| (-ranked.rank, -dtz.unwrap_or(0)));
        for (ranked, wdl, dtz) in rows {
            let result = wdl.map_or("?", |wdl| (-wdl).name());
            let dtz = dtz.map_or_else(|| "-".to_string(), |dtz| dtz.to_string());
            println!("  {:<6} {result:<13} dtz {dtz}", ranked.mv.to_string());
        }
    }
    ExitCode::SUCCESS
}

/// `prime book …` : le livre d'ouvertures (voir `prime::book`).
fn cmd_book(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("export") => book_export(&args[1..]),
        Some("verify") => book_verify(&args[1..]),
        _ => book_show(args),
    }
}

/// `prime book [--file <book.bin>] [<fen> | startpos] [moves <move>...]` :
/// coups du livre dans la position, avec leur part.
fn book_show(args: &[String]) -> ExitCode {
    let (book, args) = match args {
        [flag, path, rest @ ..] if flag == "--file" => match Book::open(Path::new(path)) {
            Ok(book) => (book, rest),
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        },
        _ => (Book::builtin().clone(), args),
    };
    let board = match position_from_args(args) {
        Ok(board) => board,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    println!("{board}\n");
    let moves = book.moves(&board);
    if moves.is_empty() {
        println!("Position not in the book");
        return ExitCode::SUCCESS;
    }
    let total: u32 = moves.iter().map(|&(_, weight)| u32::from(weight)).sum();
    println!("Book moves:");
    for (mv, weight) in moves {
        println!(
            "  {:<8} {:<6} weight {:>5}  {:>3} %",
            san::format(&board, mv),
            mv.to_string(),
            weight,
            (u32::from(weight) * 200 + total) / (2 * total)
        );
    }
    ExitCode::SUCCESS
}

/// `prime book export <file>` : le livre intégré au format Polyglot.
fn book_export(args: &[String]) -> ExitCode {
    let [path] = args else {
        eprintln!("usage: prime book export <file>");
        return ExitCode::from(2);
    };
    let book = Book::builtin();
    match fs::write(path, book.to_polyglot()) {
        Ok(()) => {
            println!("{} entries written to {path}", book.len());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {path}: {err}");
            ExitCode::FAILURE
        }
    }
}

/// `prime book verify [--depth <n>] [--threads <n>] [--margin <cp>] [--ends]` :
/// cherche chaque position du livre intégré à la profondeur donnée, et
/// signale les coups du livre que la recherche juge moins bons que son
/// propre choix de plus de `margin` centipions. Donne aussi le score de la
/// position où finit chaque variante, du point de vue des blancs ; avec
/// `--ends`, seulement ce score, chaque position cherchée avec une table de
/// transposition vide (un résultat reproductible avec un seul fil).
fn book_verify(args: &[String]) -> ExitCode {
    let settings =
        parse_options(args, &["depth", "threads", "margin"], &["ends"]).and_then(|options| {
            Ok((
                option(&options, "depth", 16u32)?,
                option(&options, "threads", default_threads())?,
                option(&options, "margin", 50)?,
                options.contains_key("ends"),
            ))
        });
    let (depth, threads, margin, ends_only) = match settings {
        Ok((depth, threads, margin, ends_only)) if (1..=MAX_DEPTH).contains(&depth) => {
            (depth, threads, margin, ends_only)
        }
        Ok(_) => {
            eprintln!("error: depth must be between 1 and {MAX_DEPTH}");
            return ExitCode::from(2);
        }
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    let lines = match book::parse_lines(book::LINES) {
        Ok(lines) => lines,
        Err(err) => {
            eprintln!("error: built-in book: {err}");
            return ExitCode::FAILURE;
        }
    };
    let mut searcher = Searcher::with_hash_mb(256);
    searcher.set_threads(threads.clamp(1, MAX_THREADS));
    let start = Instant::now();
    let mut checked = HashSet::new();
    let mut flagged = 0;
    for line in &lines {
        match line.side {
            Some(Color::White) => println!("{} [White only]", line.name),
            Some(Color::Black) => println!("{} [Black only]", line.name),
            None => println!("{}", line.name),
        }
        let mut board = Board::startpos();
        for &mv in &line.moves {
            if !ends_only && checked.insert((board.hash(), mv)) {
                let best = searcher.search(&mut board, depth);
                let book_score = if best.best_move == Some(mv) {
                    best.score
                } else {
                    let limits = Limits {
                        depth: Some(depth),
                        search_moves: vec![mv],
                        ..Limits::default()
                    };
                    searcher.think(&mut board, &limits, |_| {}).score
                };
                let loss = best.score - book_score;
                if loss > margin {
                    flagged += 1;
                    let number = board.fullmove_number();
                    let dots = if board.side_to_move() == Color::White {
                        "."
                    } else {
                        "..."
                    };
                    let best_move = best
                        .best_move
                        .map_or("-".to_string(), |best| san::format(&board, best));
                    println!(
                        "  {number}{dots}{}: {} against {best_move} {} ({loss} cp worse)",
                        san::format(&board, mv),
                        UciScore(book_score),
                        UciScore(best.score)
                    );
                }
            }
            board.make_move(mv);
        }
        if ends_only {
            searcher.clear();
        }
        let end = searcher.search(&mut board, depth);
        let white = match board.side_to_move() {
            Color::White => end.score,
            Color::Black => -end.score,
        };
        println!("  end of line: {} for White", UciScore(white));
    }
    if ends_only {
        println!(
            "\n{} line ends searched to depth {depth} in {}",
            lines.len(),
            format_duration(start.elapsed())
        );
    } else {
        println!(
            "\n{} book moves searched to depth {depth} in {}: {flagged} more than {margin} cp \
             worse than the search's choice",
            checked.len(),
            format_duration(start.elapsed())
        );
    }
    ExitCode::SUCCESS
}

/// `prime perft <depth> [<fen> | startpos] [moves <move>...]`
fn cmd_perft(args: &[String]) -> ExitCode {
    let Some(depth) = args.first().and_then(|arg| arg.parse::<u32>().ok()) else {
        eprintln!("usage: prime perft <depth> [<fen> | startpos] [moves <move>...]");
        return ExitCode::from(2);
    };
    let mut board = match position_from_args(&args[1..]) {
        Ok(board) => board,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    prime::init();
    println!("{board}\n");

    let start = Instant::now();
    let mut lines: Vec<(String, u64)> = if depth == 0 {
        Vec::new()
    } else {
        divide(&mut board, depth)
            .into_iter()
            .map(|(mv, nodes)| (mv.to_string(), nodes))
            .collect()
    };
    let elapsed = start.elapsed();
    lines.sort();

    for (mv, nodes) in &lines {
        println!("{mv}: {nodes}");
    }
    let total: u64 = if depth == 0 {
        1
    } else {
        lines.iter().map(|(_, nodes)| nodes).sum()
    };
    println!();
    println!("Moves: {}", lines.len());
    println!("Nodes searched: {total}");
    println!(
        "Time: {:.3} s ({})",
        elapsed.as_secs_f64(),
        format_speed(total, elapsed)
    );
    ExitCode::SUCCESS
}

/// Position décrite par `[<fen> | startpos] [moves <move>...]`. La FEN peut
/// être passée en un seul argument (entre guillemets) ou en plusieurs.
fn position_from_args(args: &[String]) -> Result<Board, String> {
    let split = args
        .iter()
        .position(|arg| arg == "moves")
        .unwrap_or(args.len());
    let (position, moves) = args.split_at(split);
    let words = position.join(" ");
    let fen = words.trim();
    let fen = fen.strip_prefix("fen ").unwrap_or(fen);
    let mut board = if fen.is_empty() || fen == "startpos" {
        Board::startpos()
    } else {
        Board::from_fen(fen).map_err(|err| err.to_string())?
    };
    // `moves` commence par le mot-clé lui-même, s'il est présent.
    for text in moves.iter().skip(1) {
        let mv = board
            .parse_uci_move(text)
            .ok_or_else(|| format!("illegal move '{text}' in position {}", board.to_fen()))?;
        board.make_move(mv);
    }
    Ok(board)
}

/// `prime perft-suite` : compare perft aux valeurs du Chess Programming Wiki,
/// à chaque profondeur.
fn cmd_perft_suite() -> ExitCode {
    prime::init();

    let start = Instant::now();
    let mut checks = 0;
    let mut failures = 0;
    for position in REFERENCE_POSITIONS {
        println!("{}: {}", position.name, position.fen);
        let mut board = Board::from_fen(position.fen).expect("FEN de référence valide");
        for (depth, &expected) in (1..).zip(position.expected) {
            let start = Instant::now();
            let nodes = perft(&mut board, depth);
            let elapsed = start.elapsed();
            checks += 1;
            let status = if nodes == expected {
                "ok"
            } else {
                failures += 1;
                "FAIL"
            };
            println!(
                "  depth {depth}: expected {expected:>11}  got {nodes:>11}  {status:<4} {:>8.3} s",
                elapsed.as_secs_f64()
            );
        }
    }

    println!();
    if failures == 0 {
        println!(
            "All {checks} checks passed in {:.1} s.",
            start.elapsed().as_secs_f64()
        );
        ExitCode::SUCCESS
    } else {
        println!("{failures} of {checks} checks FAILED.");
        ExitCode::FAILURE
    }
}

/// `prime bench [perft | search [<threads>]]` : vitesse de perft et de la
/// recherche sur les positions de référence (les deux si rien n'est précisé,
/// la recherche avec un seul fil).
fn cmd_bench(args: &[String]) -> ExitCode {
    prime::init();
    match args.first().map(String::as_str) {
        None => {
            let perft_status = bench_perft();
            println!();
            bench_search(1);
            perft_status
        }
        Some("perft") => bench_perft(),
        Some("search") => {
            let threads = match args.get(1) {
                None => Some(1),
                Some(arg) => arg.parse::<usize>().ok(),
            };
            let (Some(threads @ 1..=MAX_THREADS), None) = (threads, args.get(2)) else {
                eprintln!("usage: prime bench search [<threads 1-{MAX_THREADS}>]");
                return ExitCode::from(2);
            };
            bench_search(threads);
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("error: unknown benchmark '{other}' (expected 'perft' or 'search')");
            ExitCode::from(2)
        }
    }
}

/// Profondeur du banc d'essai de la recherche pour chaque position de
/// référence, choisie pour que chacune prenne une fraction de seconde.
const SEARCH_BENCH_DEPTHS: &[(&str, u32)] = &[
    ("startpos", 16),
    ("kiwipete", 17),
    ("position3", 25),
    ("position4", 18),
    ("position4-mirrored", 18),
    ("position5", 17),
    ("position6", 18),
];

/// Recherche jusqu'à une profondeur fixe sur les positions de référence, table
/// de transposition vidée avant chacune. Avec un seul fil, le nombre total de
/// nœuds sert de signature : il ne change que si la recherche ou l'évaluation
/// change. Avec plusieurs fils, il varie d'une exécution à l'autre, et le
/// temps mesure ce que les fils auxiliaires font gagner à profondeur égale.
fn bench_search(threads: usize) {
    let threads_note = match threads {
        1 => String::new(),
        n => format!(", {n} threads"),
    };
    println!("{ENGINE_NAME} {ENGINE_VERSION} search benchmark (fixed depth{threads_note})\n");
    println!(
        "{:<20} {:>5} {:>12} {:>9} {:>12}  {:<9} score",
        "position", "depth", "nodes", "time (s)", "speed", "best move"
    );

    let mut searcher = Searcher::new();
    searcher.set_threads(threads);
    let mut total_nodes = 0;
    let mut total_time = Duration::ZERO;
    for &(name, depth) in SEARCH_BENCH_DEPTHS {
        let position = REFERENCE_POSITIONS
            .iter()
            .find(|position| position.name == name)
            .expect("position de référence connue");
        let mut board = Board::from_fen(position.fen).expect("FEN de référence valide");
        searcher.clear();
        let start = Instant::now();
        let result = searcher.search(&mut board, depth);
        let elapsed = start.elapsed();
        total_nodes += result.nodes;
        total_time += elapsed;
        let best_move = result
            .best_move
            .map_or_else(|| "(none)".to_string(), |mv| mv.to_string());
        println!(
            "{:<20} {:>5} {:>12} {:>9.3} {:>12}  {:<9} {}",
            name,
            depth,
            result.nodes,
            elapsed.as_secs_f64(),
            format_speed(result.nodes, elapsed),
            best_move,
            UciScore(result.score)
        );
    }
    println!("{}", "-".repeat(80));
    println!(
        "{:<20} {:>5} {:>12} {:>9.3} {:>12}",
        "total",
        "",
        total_nodes,
        total_time.as_secs_f64(),
        format_speed(total_nodes, total_time)
    );
}

/// Perft (comptage des feuilles) sur les positions de référence, avec contrôle
/// des résultats.
fn bench_perft() -> ExitCode {
    println!("{ENGINE_NAME} {ENGINE_VERSION} perft benchmark (leaf moves counted without being played)\n");
    println!(
        "{:<20} {:>5} {:>12} {:>9} {:>12}  check",
        "position", "depth", "nodes", "time (s)", "speed"
    );

    let mut total_nodes = 0;
    let mut total_time = Duration::ZERO;
    let mut all_ok = true;
    for position in REFERENCE_POSITIONS {
        let depth = position.bench_depth;
        let mut board = Board::from_fen(position.fen).expect("FEN de référence valide");
        let start = Instant::now();
        let nodes = perft(&mut board, depth);
        let elapsed = start.elapsed();
        let ok = nodes == position.expected[depth as usize - 1];
        all_ok &= ok;
        total_nodes += nodes;
        total_time += elapsed;
        println!(
            "{:<20} {:>5} {:>12} {:>9.3} {:>12}  {}",
            position.name,
            depth,
            nodes,
            elapsed.as_secs_f64(),
            format_speed(nodes, elapsed),
            if ok { "ok" } else { "MISMATCH" }
        );
    }
    println!("{}", "-".repeat(70));
    println!(
        "{:<20} {:>5} {:>12} {:>9.3} {:>12}",
        "total",
        "",
        total_nodes,
        total_time.as_secs_f64(),
        format_speed(total_nodes, total_time)
    );

    if all_ok {
        ExitCode::SUCCESS
    } else {
        eprintln!("error: some node counts differ from the reference values");
        ExitCode::FAILURE
    }
}

/// Graine de `prime openings` quand aucune n'est donnée.
const DEFAULT_OPENINGS_SEED: u64 = 1;

/// `prime openings <count> [<seed>]` : positions d'ouverture équilibrées pour
/// les tournois, une par ligne au format EPD sur la sortie standard ; la
/// progression s'affiche sur la sortie d'erreur. Chaque ligne est écrite dès
/// qu'elle est trouvée : une génération interrompue garde ses positions.
fn cmd_openings(args: &[String]) -> ExitCode {
    let count = args.first().and_then(|arg| arg.parse::<usize>().ok());
    let seed = match args.get(1) {
        None => Some(DEFAULT_OPENINGS_SEED),
        Some(arg) => arg.parse::<u64>().ok(),
    };
    let (Some(count), Some(seed), None) = (count, seed, args.get(2)) else {
        eprintln!("usage: prime openings <count> [<seed>]");
        return ExitCode::from(2);
    };
    prime::init();

    let progress = std::io::stderr().is_terminal();
    let start = Instant::now();
    let mut stdout = std::io::stdout().lock();
    let mut written = 0;
    for position in Openings::new(seed, OpeningSettings::default()).take(count) {
        if let Err(err) = writeln!(stdout, "{position}") {
            // Lecteur parti (`prime openings 100 | head`) : rien d'anormal.
            if err.kind() == std::io::ErrorKind::BrokenPipe {
                return ExitCode::SUCCESS;
            }
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
        written += 1;
        if progress {
            eprint!(
                "\r{written}/{count} positions, {:.0} s",
                start.elapsed().as_secs_f64()
            );
        }
    }
    if progress {
        eprintln!();
    }
    eprintln!(
        "{written} positions in {:.1} s (seed {seed})",
        start.elapsed().as_secs_f64()
    );
    if written < count {
        eprintln!("error: no new balanced position found, stopped after {written}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Options `--<nom> <valeur>` (noms de `valued`) et drapeaux `--<nom>` (noms
/// de `switches`) placés après les arguments obligatoires d'une commande.
/// Un drapeau a pour valeur la chaîne vide.
fn parse_options<'a>(
    args: &'a [String],
    valued: &[&str],
    switches: &[&str],
) -> Result<HashMap<&'a str, &'a str>, String> {
    let mut options = HashMap::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let name = arg
            .strip_prefix("--")
            .ok_or_else(|| format!("unexpected argument '{arg}'"))?;
        if switches.contains(&name) {
            options.insert(name, "");
        } else if valued.contains(&name) {
            let value = args
                .next()
                .ok_or_else(|| format!("missing value after '--{name}'"))?;
            options.insert(name, value.as_str());
        } else {
            return Err(format!("unknown option '--{name}'"));
        }
    }
    Ok(options)
}

/// Valeur de l'option `--<name>`, ou `default` si elle est absente.
fn option<T: FromStr>(options: &HashMap<&str, &str>, name: &str, default: T) -> Result<T, String> {
    match options.get(name) {
        None => Ok(default),
        Some(text) => text
            .parse()
            .map_err(|_| format!("invalid value '{text}' for '--{name}'")),
    }
}

/// Nombre de fils par défaut des commandes `datagen` et `train` : un par
/// cœur logique.
fn default_threads() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get())
}

/// Durée lisible, par exemple « 1 h 05 min » ou « 42 s ».
fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match seconds {
        0..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min {:02} s", seconds / 60, seconds % 60),
        _ => format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// `prime datagen <positions> <file> [options]` : positions d'entraînement
/// tirées de parties de Prime contre lui-même (voir `prime::nnue::datagen`).
/// L'avancement s'affiche sur la sortie d'erreur, le bilan sur la sortie
/// standard.
fn cmd_datagen(args: &[String]) -> ExitCode {
    const USAGE: &str = "usage: prime datagen <positions> <file> [--threads <n>] [--nodes <n>] [--seed <n>] [--classic]";
    let positions = args.first().and_then(|arg| arg.parse::<u64>().ok());
    let (Some(positions), Some(path)) = (positions, args.get(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let settings = parse_options(&args[2..], &["threads", "nodes", "seed"], &["classic"]).and_then(
        |options| {
            let settings = DatagenSettings {
                positions,
                threads: option(&options, "threads", default_threads())?,
                nodes: option(&options, "nodes", DatagenSettings::default().nodes)?,
                seed: option(&options, "seed", 0)?,
                evaluator: if options.contains_key("classic") {
                    Evaluator::Classic
                } else {
                    Evaluator::embedded()
                },
                ..DatagenSettings::default()
            };
            if !(1..=MAX_THREADS).contains(&settings.threads) || settings.nodes == 0 {
                return Err(format!(
                    "expected 1 to {MAX_THREADS} threads and at least one node"
                ));
            }
            Ok(settings)
        },
    );
    let settings = match settings {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("error: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    prime::init();

    let evaluation = match settings.evaluator {
        Evaluator::Classic => "classic",
        Evaluator::Network(_) => "network",
    };
    eprintln!(
        "{positions} positions, {} threads, {} nodes per move, {evaluation} evaluation, seed {}",
        settings.threads, settings.nodes, settings.seed
    );
    let result = datagen::generate(&settings, Path::new(path), |report| {
        eprintln!("{}", datagen_progress(report, positions));
    });
    match result {
        Ok(report) => {
            println!("{}", datagen_progress(&report, positions));
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {path}: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Bilan d'une génération : positions, parties et leurs résultats, vitesse,
/// et temps restant si elle n'est pas finie.
fn datagen_progress(report: &DatagenReport, target: u64) -> String {
    let seconds = report.elapsed.as_secs_f64().max(1e-9);
    let rate = report.positions as f64 / seconds;
    let percent = |count: u64| 100.0 * count as f64 / report.games.max(1) as f64;
    let mut line = format!(
        "{}/{target} positions, {} games (white {:.0} %, draws {:.0} %, black {:.0} %), \
         {rate:.0} positions/s, {}",
        report.positions,
        report.games,
        percent(report.white_wins),
        percent(report.draws),
        percent(report.black_wins),
        format_duration(report.elapsed)
    );
    if report.positions < target && rate > 0.0 {
        let left = (target - report.positions) as f64 / rate;
        line += &format!(", {} left", format_duration(Duration::from_secs_f64(left)));
    }
    line
}

/// `prime train <data> <network> [options]` : entraîne un réseau sur des
/// positions générées par `prime datagen`. Le réseau quantifié est enregistré
/// à la fin de chaque époque : un entraînement interrompu garde son dernier
/// réseau.
fn cmd_train(args: &[String]) -> ExitCode {
    const USAGE: &str = "usage: prime train <data> <network> [--epochs <n>] [--batch <n>] [--lr <x>] [--wdl <x>] [--threads <n>] [--seed <n>]";
    let (Some(data), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let defaults = TrainSettings::default();
    let settings = parse_options(
        &args[2..],
        &["epochs", "batch", "lr", "wdl", "threads", "seed"],
        &[],
    )
    .and_then(|options| {
        let settings = TrainSettings {
            hidden: HIDDEN,
            epochs: option(&options, "epochs", defaults.epochs)?,
            batch_size: option(&options, "batch", defaults.batch_size)?,
            lr: option(&options, "lr", defaults.lr)?,
            wdl: option(&options, "wdl", defaults.wdl)?,
            threads: option(&options, "threads", default_threads())?,
            seed: option(&options, "seed", defaults.seed)?,
        };
        let valid = settings.epochs >= 1
            && settings.batch_size >= 1
            && settings.lr > 0.0
            && (0.0..=1.0).contains(&settings.wdl)
            && (1..=MAX_THREADS).contains(&settings.threads);
        if !valid {
            return Err(
                "expected epochs, batch and lr above zero, wdl between 0 and 1, \
                        and 1 to 256 threads"
                    .to_string(),
            );
        }
        Ok(settings)
    });
    let settings = match settings {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("error: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let records = match read_records(Path::new(data)) {
        Ok(records) if !records.is_empty() => records,
        Ok(_) => {
            eprintln!("error: {data}: no training position");
            return ExitCode::FAILURE;
        }
        Err(err) => {
            eprintln!("error: {data}: {err}");
            return ExitCode::FAILURE;
        }
    };
    let count = |outcome| records.iter().filter(|r| r.outcome() == outcome).count();
    let percent = |n: usize| 100.0 * n as f64 / records.len() as f64;
    println!(
        "{} positions (white wins {:.0} %, draws {:.0} %, black wins {:.0} %)",
        records.len(),
        percent(count(Outcome::WhiteWins)),
        percent(count(Outcome::Draw)),
        percent(count(Outcome::BlackWins))
    );
    println!(
        "{} epochs, batches of {}, learning rate {}, result weight {}, {} threads, seed {}",
        settings.epochs,
        settings.batch_size,
        settings.lr,
        settings.wdl,
        settings.threads,
        settings.seed
    );

    // Le réseau pourra-t-il être enregistré ? Mieux vaut le savoir avant
    // l'entraînement (le fichier n'est pas modifié).
    if let Err(err) = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(output)
    {
        eprintln!("error: {output}: {err}");
        return ExitCode::FAILURE;
    }
    let mut save_error = None;
    train::train(records, &settings, |net, report| {
        println!("{}", epoch_line(report, settings.epochs));
        let saved = net
            .quantize()
            .map_err(|err| err.to_string())
            .and_then(|quantized| {
                fs::write(output, quantized.to_bytes()).map_err(|err| err.to_string())
            });
        if let Err(err) = saved {
            eprintln!("error: {output}: {err}");
            save_error = Some(err);
        }
    });
    if save_error.is_some() {
        return ExitCode::FAILURE;
    }
    println!("Network saved to {output}");
    ExitCode::SUCCESS
}

/// Bilan d'une époque d'entraînement.
fn epoch_line(report: &EpochReport, epochs: u32) -> String {
    let validation = report
        .validation_loss
        .map_or_else(|| "-".to_string(), |loss| format!("{loss:.6}"));
    format!(
        "epoch {:>3}/{epochs}  train loss {:.6}  validation loss {validation}  lr {:.2e}  {}",
        report.epoch,
        report.train_loss,
        report.lr,
        format_duration(report.elapsed)
    )
}

/// Vitesse lisible, par exemple « 152.3 Mnps ».
fn format_speed(nodes: u64, elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        return "-".to_string();
    }
    let nps = nodes as f64 / seconds;
    if nps >= 1e6 {
        format!("{:.1} Mnps", nps / 1e6)
    } else if nps >= 1e3 {
        format!("{:.1} knps", nps / 1e3)
    } else {
        format!("{nps:.0} nps")
    }
}
