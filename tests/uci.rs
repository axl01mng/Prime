//! Tests du protocole UCI de bout en bout : le programme `prime` est lancé
//! comme le ferait une interface graphique, les commandes passent par son
//! entrée standard et les réponses sont lues sur sa sortie standard.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use prime::board::Board;

/// Délai maximal d'attente d'une réponse : au-delà, le test échoue au lieu de
/// rester bloqué.
const TIMEOUT: Duration = Duration::from_secs(10);

struct Engine {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Engine {
    fn start() -> Engine {
        let mut child = Command::new(env!("CARGO_BIN_EXE_prime"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("lancement de prime");
        let stdout = child.stdout.take().unwrap();
        // Un fil lit la sortie ligne à ligne, pour pouvoir attendre avec un
        // délai maximal.
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Engine {
            stdin: child.stdin.take(),
            child,
            lines,
        }
    }

    fn send(&mut self, command: &str) {
        let stdin = self.stdin.as_mut().expect("entrée encore ouverte");
        writeln!(stdin, "{command}").unwrap();
        stdin.flush().unwrap();
    }

    /// Lit les lignes jusqu'à celle qui commence par `prefix` (incluse).
    fn read_until(&mut self, prefix: &str) -> Vec<String> {
        let deadline = Instant::now() + TIMEOUT;
        let mut lines = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(remaining) {
                Ok(line) => {
                    let done = line.starts_with(prefix);
                    lines.push(line);
                    if done {
                        return lines;
                    }
                }
                Err(_) => panic!("pas de ligne « {prefix} » ; reçu : {lines:#?}"),
            }
        }
    }

    /// Ferme l'entrée et vérifie que le programme se termine normalement.
    fn wait_for_exit(mut self) {
        self.stdin.take();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{status}");
                return;
            }
            assert!(Instant::now() < deadline, "prime ne s'est pas terminé");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // En cas d'échec du test, ne pas laisser de processus derrière soi.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn best_move(lines: &[String]) -> String {
    let last = lines.last().unwrap();
    last.strip_prefix("bestmove ")
        .unwrap_or_else(|| panic!("{last}"))
        .to_string()
}

#[test]
fn handshake_and_quit() {
    let mut engine = Engine::start();
    engine.send("uci");
    let lines = engine.read_until("uciok");
    assert!(lines[0].starts_with("id name Prime "));
    assert_eq!(lines[1], "id author Axel Besombes");
    engine.send("isready");
    assert_eq!(engine.read_until("readyok"), ["readyok"]);
    engine.send("quit");
    engine.wait_for_exit();
}

#[test]
fn a_short_game() {
    let mut engine = Engine::start();
    engine.send("uci");
    engine.read_until("uciok");
    engine.send("ucinewgame");
    engine.send("isready");
    engine.read_until("readyok");

    // Trois coups de chaque camp, en ajoutant à chaque fois le coup du moteur.
    let mut moves: Vec<String> = Vec::new();
    for _ in 0..3 {
        engine.send(&format!("position startpos moves {}", moves.join(" ")));
        engine.send("go depth 3");
        let lines = engine.read_until("bestmove");
        assert!(lines.iter().any(|line| line.starts_with("info depth 3 ")));
        let mv = best_move(&lines);

        let mut board = Board::startpos();
        for text in &moves {
            let played = board.parse_uci_move(text).unwrap();
            board.make_move(played);
        }
        assert!(board.parse_uci_move(&mv).is_some(), "{mv} illégal");
        moves.push(mv);
    }
    engine.send("quit");
    engine.wait_for_exit();
}

#[test]
fn stop_and_isready_during_an_infinite_search() {
    let mut engine = Engine::start();
    engine
        .send("position fen r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
    engine.send("go infinite");
    // Le moteur répond pendant qu'il cherche, sans donner de coup.
    engine.send("isready");
    let lines = engine.read_until("readyok");
    assert!(!lines.iter().any(|line| line.starts_with("bestmove")));
    thread::sleep(Duration::from_millis(200));
    engine.send("stop");
    let lines = engine.read_until("bestmove");
    assert!(lines.iter().any(|line| line.starts_with("info depth ")));
    engine.send("quit");
    engine.wait_for_exit();
}

#[test]
fn clock_search_answers_in_time() {
    let mut engine = Engine::start();
    engine.send("isready");
    engine.read_until("readyok");
    engine.send("position startpos moves e2e4 c7c5");
    let start = Instant::now();
    engine.send("go wtime 3000 btime 3000 winc 100 binc 100");
    let lines = engine.read_until("bestmove");
    let elapsed = start.elapsed();
    best_move(&lines);
    // 3 s à la pendule : au plus 3 × (3 s / 30 + 75 ms), soit environ 0,5 s.
    assert!(elapsed < Duration::from_millis(1_500), "{elapsed:?}");
    engine.send("quit");
    engine.wait_for_exit();
}

#[test]
fn end_of_input_lets_a_limited_search_finish() {
    // Commandes envoyées par un script, sans `quit` : la recherche va à son
    // terme et donne son coup avant que le programme se termine.
    let mut engine = Engine::start();
    engine.send("position startpos");
    engine.send("go depth 5");
    engine.stdin.take();
    let lines = engine.read_until("bestmove");
    assert!(lines.iter().any(|line| line.starts_with("info depth 5 ")));
    engine.wait_for_exit();
}
