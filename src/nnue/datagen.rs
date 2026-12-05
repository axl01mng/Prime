//! Génération des données d'entraînement : parties de Prime contre lui-même.
//!
//! Chaque partie commence par quelques demi-coups joués au hasard, pour que
//! les parties diffèrent, puis Prime joue les deux camps. Chaque coup est
//! choisi par une recherche courte, limitée à un nombre fixe de nœuds. Chaque
//! position est enregistrée avec le score de cette recherche puis, la partie
//! finie, avec son résultat ([`Record`]). Le réseau apprend des deux : le
//! score dit ce que vaut la position selon une recherche, le résultat ce
//! qu'il en est advenu.
//!
//! Certaines positions ne sont pas enregistrées, parce que leur évaluation
//! statique n'a guère de sens et que la recherche la corrige de toute façon :
//! roi en échec, ou meilleur coup qui prend ou qui promeut (la position n'est
//! pas calme). Les scores de mat ne sont pas enregistrés non plus.
//!
//! Pour ne pas jouer jusqu'au bout des parties jouées d'avance, la partie est
//! arbitrée :
//! - victoire dès qu'une recherche trouve un mat, ou quand le score dépasse
//!   [`WIN_SCORE`] en faveur du même camp pendant [`WIN_PLIES`] demi-coups ;
//! - nulle dès qu'une position se répète (comme pour la recherche), par la
//!   règle des 50 coups ou faute de matériel pour mater ;
//! - nulle quand le score reste entre ±[`DRAW_SCORE`] pendant [`DRAW_PLIES`]
//!   demi-coups, passé le demi-coup [`DRAW_MIN_PLY`], ou au-delà de
//!   [`MAX_GAME_PLIES`] demi-coups.
//!
//! Chaque fil joue ses parties avec son propre tirage au hasard. Un seul fil
//! écrit les positions dans le fichier, partie par partie, jusqu'au nombre
//! demandé. Avec un seul fil, la même graine donne le même fichier ; avec
//! plusieurs, l'ordre d'arrivée des parties dépend de la vitesse des fils.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use crate::board::Board;
use crate::eval::Value;
use crate::nnue::data::{Outcome, Record};
use crate::rng::Rng;
use crate::search::{is_mate_score, Evaluator, Limits, Searcher};
use crate::types::{Color, PieceType};

/// Score (en centipions, en valeur absolue) au-delà duquel une partie est
/// considérée comme gagnée, s'il dure [`WIN_PLIES`] demi-coups.
pub const WIN_SCORE: Value = 2_000;

/// Demi-coups consécutifs au-delà de [`WIN_SCORE`] pour déclarer la victoire.
pub const WIN_PLIES: u32 = 4;

/// Score (en valeur absolue) en deçà duquel une partie est considérée comme
/// nulle, s'il dure [`DRAW_PLIES`] demi-coups.
pub const DRAW_SCORE: Value = 10;

/// Demi-coups consécutifs en deçà de [`DRAW_SCORE`] pour déclarer la nulle.
pub const DRAW_PLIES: u32 = 12;

/// Pas de nulle d'après le score avant ce demi-coup.
pub const DRAW_MIN_PLY: u32 = 80;

/// Longueur maximale d'une partie, en demi-coups : au-delà, elle est nulle.
pub const MAX_GAME_PLIES: u32 = 400;

/// Intervalle entre deux bilans d'avancement.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(10);

/// Réglages de la génération.
#[derive(Clone, Copy, Debug)]
pub struct DatagenSettings {
    /// Nombre de positions à produire.
    pub positions: u64,
    /// Fils de génération : chacun joue ses propres parties.
    pub threads: usize,
    /// Nœuds de la recherche de chaque coup.
    pub nodes: u64,
    /// Demi-coups joués au hasard au début de chaque partie : ce nombre ou le
    /// suivant, pour que chaque camp ait le trait aussi souvent l'un que
    /// l'autre après l'ouverture.
    pub random_plies: u32,
    /// Une partie dont la première position jouée par Prime est jugée plus
    /// déséquilibrée que ce score (en valeur absolue) est écartée.
    pub max_opening_score: Value,
    /// Graine du tirage des coups joués au hasard.
    pub seed: u64,
    /// Évaluation des recherches.
    pub evaluator: Evaluator,
    /// Table de transposition de chaque fil, en mégaoctets.
    pub hash_mb: usize,
}

impl Default for DatagenSettings {
    fn default() -> DatagenSettings {
        DatagenSettings {
            positions: 1_000_000,
            threads: 1,
            nodes: 5_000,
            random_plies: 8,
            max_opening_score: 1_000,
            seed: 0,
            evaluator: Evaluator::embedded(),
            hash_mb: 16,
        }
    }
}

/// Bilan d'une génération, en cours ou terminée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DatagenReport {
    /// Positions écrites.
    pub positions: u64,
    /// Parties dont des positions ont été écrites.
    pub games: u64,
    /// Résultats de ces parties.
    pub white_wins: u64,
    pub draws: u64,
    pub black_wins: u64,
    /// Durée de la génération.
    pub elapsed: Duration,
}

/// Positions retenues d'une partie, et son résultat.
struct Game {
    records: Vec<Record>,
    outcome: Outcome,
}

/// Écrit `settings.positions` positions dans le fichier `path`. `progress`
/// reçoit un bilan provisoire toutes les dix secondes environ.
pub fn generate(
    settings: &DatagenSettings,
    path: &Path,
    progress: impl FnMut(&DatagenReport),
) -> io::Result<DatagenReport> {
    let mut out = BufWriter::new(File::create(path)?);
    let report = generate_to(settings, &mut out, progress)?;
    out.flush()?;
    Ok(report)
}

/// Comme [`generate`], en écrivant dans `out`.
pub fn generate_to<W: Write>(
    settings: &DatagenSettings,
    out: &mut W,
    mut progress: impl FnMut(&DatagenReport),
) -> io::Result<DatagenReport> {
    let start = Instant::now();
    let mut report = DatagenReport::default();
    if settings.positions == 0 {
        return Ok(report);
    }
    let done = AtomicBool::new(false);
    let (sender, receiver) = sync_channel(64);
    let written = thread::scope(|scope| {
        for index in 0..settings.threads.max(1) {
            let sender = sender.clone();
            let done = &done;
            scope.spawn(move || play_games(settings, index, done, sender));
        }
        drop(sender);
        let written = write_games(settings, out, &receiver, &mut report, start, &mut progress);
        // Les fils s'arrêtent : ils abandonnent leur partie en cours, ou
        // constatent en l'envoyant que plus personne ne la reçoit.
        done.store(true, Ordering::Relaxed);
        drop(receiver);
        written
    });
    written?;
    report.elapsed = start.elapsed();
    Ok(report)
}

/// Fil d'écriture : reçoit les parties et écrit leurs positions, jusqu'au
/// nombre demandé (la dernière partie peut être tronquée).
fn write_games<W: Write>(
    settings: &DatagenSettings,
    out: &mut W,
    receiver: &Receiver<Game>,
    report: &mut DatagenReport,
    start: Instant,
    progress: &mut impl FnMut(&DatagenReport),
) -> io::Result<()> {
    let mut last_progress = Instant::now();
    for game in receiver {
        let wanted = settings.positions - report.positions;
        let count = game.records.len().min(wanted as usize);
        for record in &game.records[..count] {
            out.write_all(&record.to_bytes())?;
        }
        report.positions += count as u64;
        report.games += 1;
        match game.outcome {
            Outcome::WhiteWins => report.white_wins += 1,
            Outcome::Draw => report.draws += 1,
            Outcome::BlackWins => report.black_wins += 1,
        }
        if report.positions >= settings.positions {
            break;
        }
        if last_progress.elapsed() >= PROGRESS_INTERVAL {
            report.elapsed = start.elapsed();
            progress(report);
            last_progress = Instant::now();
        }
    }
    Ok(())
}

/// Fil de génération numéro `index` : joue des parties jusqu'à la fin de la
/// génération, et envoie celles qui ont des positions au fil d'écriture.
fn play_games(
    settings: &DatagenSettings,
    index: usize,
    done: &AtomicBool,
    sender: SyncSender<Game>,
) {
    let mut rng = Rng::new(settings.seed ^ ((index as u64) << 32));
    let mut searcher = Searcher::with_hash_mb(settings.hash_mb);
    searcher.set_evaluator(settings.evaluator);
    while !done.load(Ordering::Relaxed) {
        if let Some(game) = play_game(&mut searcher, &mut rng, settings, done) {
            if sender.send(game).is_err() {
                return;
            }
        }
    }
}

/// Joue une partie. `None` si elle est écartée (ouverture trop déséquilibrée,
/// fin de la génération) ou si aucune de ses positions n'est retenue.
fn play_game(
    searcher: &mut Searcher,
    rng: &mut Rng,
    settings: &DatagenSettings,
    done: &AtomicBool,
) -> Option<Game> {
    let mut board = Board::startpos();
    let random_plies = settings.random_plies + rng.below(2) as u32;
    for _ in 0..random_plies {
        let moves = board.legal_moves();
        if moves.is_empty() {
            return None;
        }
        board.make_move(moves[rng.below(moves.len())]);
    }

    // Chaque partie repart d'une table vide : elle ne dépend que du tirage.
    searcher.clear_hash();
    let limits = Limits {
        nodes: Some(settings.nodes),
        ..Limits::default()
    };
    let mut records = Vec::new();
    // Demi-coups consécutifs au-delà de WIN_SCORE : comptés positivement en
    // faveur des blancs, négativement en faveur des noirs.
    let mut win_streak: i32 = 0;
    let mut draw_streak = 0;
    let mut ply = random_plies;
    let outcome = loop {
        if let Some(outcome) = game_over(&board, ply) {
            break outcome;
        }
        if done.load(Ordering::Relaxed) {
            return None;
        }
        let result = searcher.think(&mut board, &limits, |_| {});
        let mv = result.best_move.expect("la position a des coups légaux");
        let us = board.side_to_move();
        if ply == random_plies && result.score.abs() > settings.max_opening_score {
            return None;
        }
        if is_mate_score(result.score) {
            // Un mat trouvé par la recherche est forcé.
            break Outcome::win_for(if result.score > 0 { us } else { !us });
        }
        let white_score = match us {
            Color::White => result.score,
            Color::Black => -result.score,
        };
        if !board.in_check() && !mv.is_capture() && mv.promotion().is_none() {
            // Le résultat n'est pas encore connu : il est fixé en fin de
            // partie. Un score hors mat tient dans un i16.
            records.push(Record::new(&board, white_score as i16, Outcome::Draw));
        }

        win_streak = if white_score >= WIN_SCORE {
            win_streak.max(0) + 1
        } else if white_score <= -WIN_SCORE {
            win_streak.min(0) - 1
        } else {
            0
        };
        if win_streak.unsigned_abs() >= WIN_PLIES {
            break if win_streak > 0 {
                Outcome::WhiteWins
            } else {
                Outcome::BlackWins
            };
        }
        draw_streak = if white_score.abs() <= DRAW_SCORE {
            draw_streak + 1
        } else {
            0
        };
        if ply >= DRAW_MIN_PLY && draw_streak >= DRAW_PLIES {
            break Outcome::Draw;
        }

        board.make_move(mv);
        ply += 1;
    };

    if records.is_empty() {
        return None;
    }
    for record in &mut records {
        *record = record.with_outcome(outcome);
    }
    Some(Game { records, outcome })
}

/// Résultat de la partie si elle est finie dans la position `board`, atteinte
/// au demi-coup `ply` : mat, pat, répétition, règle des 50 coups, matériel
/// insuffisant ou longueur maximale.
fn game_over(board: &Board, ply: u32) -> Option<Outcome> {
    if board.legal_moves().is_empty() {
        return Some(if board.in_check() {
            Outcome::win_for(!board.side_to_move())
        } else {
            Outcome::Draw
        });
    }
    let drawn = board.is_repetition()
        || board.halfmove_clock() >= 100
        || insufficient_material(board)
        || ply >= MAX_GAME_PLIES;
    drawn.then_some(Outcome::Draw)
}

/// Vrai si aucun camp ne peut mater : rois seuls, ou un seul fou ou cavalier
/// en tout.
fn insufficient_material(board: &Board) -> bool {
    let heavy = board.pieces(PieceType::Pawn)
        | board.pieces(PieceType::Rook)
        | board.pieces(PieceType::Queen);
    let minors = board.pieces(PieceType::Knight) | board.pieces(PieceType::Bishop);
    heavy == 0 && minors.count_ones() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nnue::data::RECORD_LEN;
    use crate::search::MATE_BOUND;

    /// Réglages réduits, pour des tests rapides.
    fn quick(positions: u64, threads: usize, seed: u64) -> DatagenSettings {
        DatagenSettings {
            positions,
            threads,
            nodes: 300,
            seed,
            evaluator: Evaluator::Classic,
            hash_mb: 1,
            ..DatagenSettings::default()
        }
    }

    fn records(bytes: &[u8]) -> Vec<Record> {
        assert_eq!(bytes.len() % RECORD_LEN, 0);
        bytes
            .chunks_exact(RECORD_LEN)
            .map(|chunk| Record::from_bytes(chunk.try_into().unwrap()).expect("position valide"))
            .collect()
    }

    #[test]
    fn the_requested_number_of_positions_is_written() {
        let mut bytes = Vec::new();
        let report = generate_to(&quick(300, 2, 1), &mut bytes, |_| {}).unwrap();
        let records = records(&bytes);
        assert_eq!(records.len(), 300);
        assert_eq!(report.positions, 300);
        assert!(report.games >= 1);
        assert_eq!(
            report.white_wins + report.draws + report.black_wins,
            report.games
        );
        assert!(records
            .iter()
            .all(|r| i32::from(r.score()).abs() < MATE_BOUND));
        // Les deux camps ont le trait.
        for color in [Color::White, Color::Black] {
            assert!(records.iter().any(|r| r.side_to_move() == color));
        }
        // Aucune position demandée : aucune partie jouée.
        let mut nothing = Vec::new();
        let report = generate_to(&quick(0, 2, 1), &mut nothing, |_| {}).unwrap();
        assert!(nothing.is_empty());
        assert_eq!(report.games, 0);
    }

    #[test]
    fn one_thread_and_one_seed_give_one_file() {
        let generate = |seed| {
            let mut bytes = Vec::new();
            generate_to(&quick(120, 1, seed), &mut bytes, |_| {}).unwrap();
            bytes
        };
        let first = generate(5);
        assert_eq!(first, generate(5));
        assert_ne!(first, generate(6));
    }

    #[test]
    fn finished_games_are_recognised() {
        let over = |fen: &str, ply| game_over(&Board::from_fen(fen).unwrap(), ply);
        // Mat du couloir : les blancs ont gagné.
        assert_eq!(
            over("R5k1/5ppp/8/8/8/8/8/6K1 b - - 1 1", 40),
            Some(Outcome::WhiteWins)
        );
        // Pat.
        assert_eq!(
            over("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", 40),
            Some(Outcome::Draw)
        );
        // Règle des 50 coups, matériel insuffisant, longueur maximale.
        assert_eq!(
            over("7k/8/8/8/8/8/8/1Q5K b - - 100 80", 40),
            Some(Outcome::Draw)
        );
        assert_eq!(
            over("7k/8/8/8/8/8/8/1N5K b - - 0 80", 40),
            Some(Outcome::Draw)
        );
        assert_eq!(over("7k/8/8/8/8/8/8/1Q5K b - - 0 80", 40), None);
        assert_eq!(
            over("7k/8/8/8/8/8/8/1Q5K b - - 0 80", MAX_GAME_PLIES),
            Some(Outcome::Draw)
        );
        // Répétition.
        let mut board = Board::startpos();
        for text in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            let mv = board.parse_uci_move(text).unwrap();
            board.make_move(mv);
        }
        assert_eq!(game_over(&board, 4), Some(Outcome::Draw));
    }

    #[test]
    fn insufficient_material_is_recognised() {
        let insufficient = |fen: &str| insufficient_material(&Board::from_fen(fen).unwrap());
        assert!(insufficient("8/8/4k3/8/8/3K4/8/8 w - - 0 1"));
        assert!(insufficient("8/8/4k3/8/8/3K4/8/6b1 w - - 0 1"));
        assert!(insufficient("8/8/4k3/8/8/3K4/8/6N1 w - - 0 1"));
        assert!(!insufficient("8/8/4k3/8/8/3K4/8/5nN1 w - - 0 1"));
        assert!(!insufficient("8/8/4k3/8/8/3K4/6P1/8 w - - 0 1"));
        assert!(!insufficient("8/8/4k3/8/8/3K4/8/6r1 w - - 0 1"));
    }
}
