//! Exécutable `prime`.
//!
//! Sans argument (ou avec `uci`), le moteur dialogue en UCI sur l'entrée et la
//! sortie standard. Les autres commandes servent au développement : recherche
//! et évaluation d'une position, perft détaillé (« divide »), suite de
//! positions de référence, benchmark et positions d'ouverture pour les
//! tournois.

use std::env;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use prime::board::Board;
use prime::eval::{evaluate, evaluate_detailed, Score, MAX_PHASE, SCALE_NORMAL};
use prime::openings::{OpeningSettings, Openings};
use prime::perft::{divide, perft, REFERENCE_POSITIONS};
use prime::search::{Limits, Searcher, UciScore, MAX_DEPTH, MAX_THREADS};
use prime::{uci, ENGINE_NAME, ENGINE_VERSION};

const USAGE: &str = "\
Usage:
  prime                        start in UCI mode (default)
  prime search <depth> [<fen> | startpos] [moves <move>...]
                               search the position to a fixed depth (alpha-beta)
  prime eval [<fen> | startpos] [moves <move>...]
                               static evaluation of the position, term by term
  prime perft <depth> [<fen> | startpos] [moves <move>...]
                               perft with the node count of each move (divide)
  prime perft-suite            check the Chess Programming Wiki reference positions
  prime bench [perft | search [<threads>]]
                               speed benchmarks (both by default, one thread)
  prime openings <count> [<seed>]
                               balanced opening positions (EPD) for tournaments
  prime help                   show this help
  prime version                show the version

Examples:
  prime search 5 startpos moves e2e4 e7e5
  prime perft 4 \"r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1\" moves e1g1";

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
    ("startpos", 12),
    ("kiwipete", 10),
    ("position3", 18),
    ("position4", 11),
    ("position4-mirrored", 11),
    ("position5", 13),
    ("position6", 12),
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
        searcher.clear_hash();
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
