//! Les tables ne sont pas dans le dépôt (près d'un gigaoctet pour 5 pièces) :
//! ces tests les cherchent dans le dossier de la variable d'environnement
//! `SYZYGY_PATH`, et ne vérifient rien d'autre que la numérotation quand
//! elle est absente.

use super::*;
use crate::rng::Rng;
use crate::search::{is_decisive, Searcher, SyzygySettings, DRAW, TB_WIN};
use std::sync::Arc;

/// Les tables du dossier `SYZYGY_PATH`, ou `None` (avec un message) s'il
/// n'est pas indiqué.
fn tables() -> Option<Tablebases> {
    match std::env::var("SYZYGY_PATH") {
        Ok(path) => {
            let tables = Tablebases::open(&path);
            assert!(tables.wdl_files() > 0, "aucune table dans {path}");
            Some(tables)
        }
        Err(_) => {
            eprintln!("SYZYGY_PATH absent : test des tables ignoré");
            None
        }
    }
}

fn board(fen: &str) -> Board {
    Board::from_fen(fen).unwrap()
}

#[test]
fn material_of_a_table_name() {
    let key = Material::from_name("KRPvKR").unwrap();
    let info = key.table_info();
    assert_eq!(info.piece_count, 5);
    assert!(info.has_pawns && info.has_unique_pieces && !info.symmetric);
    // Seuls les blancs ont un pion : ils mènent.
    assert_eq!(info.pawn_count, [1, 0]);
    let info = Material::from_name("KPvKPP").unwrap().table_info();
    assert_eq!(info.pawn_count, [1, 2]);
    let info = Material::from_name("KPPvKP").unwrap().table_info();
    assert_eq!(info.pawn_count, [1, 2]);
    assert!(Material::from_name("KRvKR").unwrap().table_info().symmetric);
    assert!(
        !Material::from_name("KNNvK")
            .unwrap()
            .table_info()
            .has_unique_pieces
    );
    assert_eq!(Material::from_name("KRvR"), None);
    assert_eq!(Material::from_name("KXvK"), None);
}

#[test]
fn repetitions_since_the_last_zeroing_move() {
    let mut board = Board::startpos();
    for text in ["g1f3", "g8f6", "f3g1", "f6g8"] {
        assert!(!board.has_repeated());
        let mv = board.parse_uci_move(text).unwrap();
        board.make_move(mv);
    }
    // La position de départ est revenue.
    assert!(board.has_repeated());
    let mv = board.parse_uci_move("e2e4").unwrap();
    board.make_move(mv);
    assert!(!board.has_repeated());
}

#[test]
fn known_results() {
    let Some(tables) = tables() else { return };
    let cases = [
        ("8/8/8/4k3/8/8/8/4K3 w - - 0 1", Wdl::Draw),
        ("8/8/8/4k3/8/8/8/3QK3 w - - 0 1", Wdl::Win),
        ("8/8/8/4k3/8/8/8/3QK3 b - - 0 1", Wdl::Loss),
        ("8/8/8/4k3/8/8/8/R3K3 w - - 0 1", Wdl::Win),
        // Deux cavaliers ne forcent pas le mat ; fou et cavalier, si.
        ("8/8/8/4k3/8/8/8/1N2K1N1 w - - 0 1", Wdl::Draw),
        ("8/8/8/4k3/8/8/8/2N1KB2 w - - 0 1", Wdl::Win),
        // Pat, puis mat.
        ("k7/8/1Q6/8/8/8/8/7K b - - 0 1", Wdl::Draw),
        ("k7/1Q6/1K6/8/8/8/8/8 b - - 0 1", Wdl::Loss),
        // La dame est prise.
        ("8/8/8/8/8/2k5/2Q5/K7 b - - 0 1", Wdl::Draw),
    ];
    for (fen, expected) in cases {
        let mut board = board(fen);
        assert_eq!(tables.probe_wdl(&mut board), Some(expected), "{fen}");
        assert_eq!(board.to_fen(), Board::from_fen(fen).unwrap().to_fen());
    }
    // Avec un droit de roque, ou trop de pièces : rien.
    assert_eq!(
        tables.probe_wdl(&mut board("4k3/8/8/8/8/8/8/R3K3 w Q - 0 1")),
        None
    );
    assert_eq!(tables.probe_wdl(&mut Board::startpos()), None);
}

#[test]
fn distance_to_zeroing() {
    let Some(tables) = tables() else { return };
    // Mat en un : Dc8#. Avec la dame en b1, le roi blanc lui barre la
    // colonne : mat en deux coups, 3 demi-coups (valeurs vérifiées sur le
    // serveur de tables de lichess).
    let mut mate_in_one = board("k7/8/1K6/8/8/8/8/2Q5 w - - 0 1");
    assert_eq!(tables.probe_dtz(&mut mate_in_one), Some(1));
    assert_eq!(
        tables.probe_dtz(&mut board("k7/8/1K6/8/8/8/8/1Q6 w - - 0 1")),
        Some(3)
    );
    assert_eq!(
        tables.probe_dtz(&mut board("8/8/8/4k3/8/8/8/3QK3 w - - 0 1")),
        Some(13)
    );
    // Maté.
    assert_eq!(
        tables.probe_dtz(&mut board("k7/1Q6/1K6/8/8/8/8/8 b - - 0 1")),
        Some(-1)
    );
    // Nulle.
    assert_eq!(
        tables.probe_dtz(&mut board("8/8/8/4k3/8/8/8/1N2K1N1 w - - 0 1")),
        Some(0)
    );

    let moves: Vec<Move> = mate_in_one.legal_moves().iter().copied().collect();
    let (ranked, dtz) = tables
        .rank_root_moves(&mut mate_in_one, &moves, true)
        .unwrap();
    assert!(dtz);
    // Les coups qui gagnent d'abord, le mat parmi eux.
    assert_eq!(ranked[0].rank, MAX_DTZ);
    let best: Vec<String> = ranked
        .iter()
        .filter(|ranked| ranked.rank == MAX_DTZ)
        .map(|ranked| ranked.mv.to_string())
        .collect();
    assert!(best.contains(&"c1c8".to_string()), "{best:?}");
}

/// Position légale au hasard avec le matériel de `name` (`KRPvKR`), sans
/// roque ni prise en passant.
fn random_position(name: &str, rng: &mut Rng) -> Board {
    let (white, black) = name.split_once('v').unwrap();
    loop {
        let mut grid = [None; 64];
        let mut ok = true;
        for (side, color_upper) in [(white, true), (black, false)] {
            for c in side.chars() {
                let mut tries = 0;
                loop {
                    let sq = rng.below(64);
                    let rank = sq / 8;
                    if grid[sq].is_none() && (c != 'P' || (1..=6).contains(&rank)) {
                        grid[sq] = Some(if color_upper {
                            c
                        } else {
                            c.to_ascii_lowercase()
                        });
                        break;
                    }
                    tries += 1;
                    if tries > 1000 {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if !ok {
            continue;
        }
        let mut fen = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match grid[rank * 8 + file] {
                    Some(c) => {
                        if empty > 0 {
                            fen.push_str(&empty.to_string());
                            empty = 0;
                        }
                        fen.push(c);
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                fen.push_str(&empty.to_string());
            }
            if rank > 0 {
                fen.push('/');
            }
        }
        let side = if rng.below(2) == 0 { "w" } else { "b" };
        if let Ok(board) = Board::from_fen(&format!("{fen} {side} - - 0 1")) {
            return board;
        }
    }
}

/// Résultat ramené à gain (1), nulle (0) ou perte (-1), sans la règle des
/// 50 coups.
fn outcome(wdl: Wdl) -> i32 {
    (wdl as i32).signum()
}

/// Pour des positions tirées au hasard dans chaque table :
/// - le résultat est le meilleur des résultats des coups (le mat et le pat
///   compris) ;
/// - la distance a le signe du résultat, au plus 100 demi-coups pour un gain
///   ou une perte que la règle des 50 coups ne touche pas ;
/// - dans une position gagnée, un coup gagnant ne rallonge pas la distance.
#[test]
fn tables_are_consistent() {
    let Some(tables) = tables() else { return };
    let mut names: Vec<String> = tables
        .entries
        .iter()
        .map(|entry| {
            entry
                .wdl_path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    names.sort();
    let per_table = std::env::var("SYZYGY_POSITIONS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(30);
    let mut rng = Rng::new(2026);
    let mut checked = 0;
    for name in &names {
        for _ in 0..per_table {
            let mut board = random_position(name, &mut rng);
            let fen = board.to_fen();
            let wdl = tables
                .probe_wdl(&mut board)
                .unwrap_or_else(|| panic!("{fen}"));
            let dtz = tables
                .probe_dtz(&mut board)
                .unwrap_or_else(|| panic!("{fen}"));
            match wdl {
                Wdl::Win => assert!((1..=100).contains(&dtz), "{fen}: {dtz}"),
                Wdl::CursedWin => assert!(dtz > 100, "{fen}: {dtz}"),
                Wdl::Draw => assert_eq!(dtz, 0, "{fen}"),
                Wdl::BlessedLoss => assert!(dtz < -100, "{fen}: {dtz}"),
                Wdl::Loss => assert!((-100..=-1).contains(&dtz), "{fen}: {dtz}"),
            }

            let moves = board.legal_moves();
            let mut best = -1;
            let mut progress = false;
            if moves.is_empty() {
                best = if board.in_check() { -1 } else { 0 };
                progress = true;
            }
            for &mv in moves.iter() {
                let zeroing =
                    mv.is_capture() || board.piece_on(mv.from()).unwrap().kind == PieceType::Pawn;
                board.make_move(mv);
                let child = tables
                    .probe_wdl(&mut board)
                    .unwrap_or_else(|| panic!("{fen} {mv}"));
                let child_dtz = tables.probe_dtz(&mut board).unwrap();
                board.unmake_move(mv);
                best = best.max(-outcome(child));
                if wdl > Wdl::Draw && child < Wdl::Draw {
                    progress |= zeroing || -child_dtz <= dtz;
                }
            }
            assert_eq!(outcome(wdl), best, "{fen}: {wdl:?}");
            if wdl > Wdl::Draw {
                assert!(progress, "{fen}: aucun coup ne rapproche le gain ({dtz})");
            }
            checked += 1;
        }
    }
    eprintln!("{checked} positions vérifiées dans {} tables", names.len());
}

/// Tous les fichiers sont ouverts et leurs en-têtes décodés dès l'ouverture
/// des tables : aucun n'est écarté, et chaque table a ses deux fichiers.
#[test]
fn headers_are_decoded_when_the_tables_are_opened() {
    let Some(tables) = tables() else { return };
    assert!(tables.errors().is_empty(), "{:?}", tables.errors());
    assert_eq!(tables.dtz_files(), tables.wdl_files());
    assert!(tables.entries.iter().all(|entry| entry.dtz.is_some()));
}

/// Les consultations donnent les mêmes valeurs quel que soit le cache : avec
/// le cache par défaut, et avec le plus petit (une page par partie), qui
/// remplace sans cesse ses pages.
#[test]
fn probes_do_not_depend_on_the_cache() {
    let Some(tables) = tables() else { return };
    let path = std::env::var("SYZYGY_PATH").unwrap();
    let tiny = Tablebases::open_with_cache(&path, 0);
    let mut rng = Rng::new(11);
    let mut checked = 0;
    for name in [
        "KQvK", "KRvKB", "KPvKP", "KRPvKR", "KBNvK", "KQPvKQ", "KNNvKP", "KBBvKN",
    ] {
        for _ in 0..40 {
            let mut board = random_position(name, &mut rng);
            let fen = board.to_fen();
            let expected = (tables.probe_wdl(&mut board), tables.probe_dtz(&mut board));
            assert!(expected.0.is_some() && expected.1.is_some(), "{fen}");
            let got = (tiny.probe_wdl(&mut board), tiny.probe_dtz(&mut board));
            assert_eq!(got, expected, "{fen}");
            checked += 1;
        }
    }
    assert_eq!(checked, 320);
    assert!(tiny.cache.pages() <= tiny.cache.capacity_pages());
}

/// Un fichier abîmé est écarté dès l'ouverture, avec la raison, et sa table
/// ne compte pas.
#[test]
fn a_damaged_file_is_set_aside() {
    let dir = std::env::temp_dir().join(format!("prime-syzygy-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Taille admise pour une table (un multiple de 64, plus 16 octets), mais
    // rien de valable dedans.
    std::fs::write(dir.join("KQvK.rtbw"), vec![0x5A; 64 * 3 + 16]).unwrap();
    std::fs::write(dir.join("KRvK.rtbw"), [1, 2, 3]).unwrap();
    let tables = Tablebases::open(dir.to_str().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(tables.wdl_files(), 0);
    assert_eq!(tables.errors().len(), 2, "{:?}", tables.errors());
    assert!(tables
        .errors()
        .iter()
        .any(|e| e.contains("corrupted table")));
    assert!(tables
        .errors()
        .iter()
        .any(|e| e.contains("unexpected file size")));
}

/// Les tables jouent les deux camps : le camp qui gagne choisit un coup
/// gagnant de distance minimale, l'autre résiste le plus longtemps. Le gain
/// doit aboutir au mat sans jamais être perdu.
#[test]
fn winning_lines_end_in_mate() {
    let Some(tables) = tables() else { return };
    let mut rng = Rng::new(7);
    for name in ["KQvK", "KRvK", "KBNvK", "KPvK", "KQvKR", "KRPvKR", "KBPvKB"] {
        let mut games = 0;
        while games < 3 {
            let mut board = random_position(name, &mut rng);
            if tables.probe_wdl(&mut board) != Some(Wdl::Win) {
                continue;
            }
            games += 1;
            let winner = board.side_to_move();
            let start = board.to_fen();
            let mut plies = 0;
            loop {
                let moves = board.legal_moves();
                if moves.is_empty() {
                    assert!(board.in_check(), "{start} : pat");
                    assert_ne!(
                        board.side_to_move(),
                        winner,
                        "{start} : le gagnant est maté"
                    );
                    break;
                }
                assert!(plies < 400, "{start} : pas de mat après 400 demi-coups");
                let list: Vec<Move> = moves.iter().copied().collect();
                let (ranked, _) = tables.rank_root_moves(&mut board, &list, true).unwrap();
                let best_rank = ranked[0].rank;
                if board.side_to_move() == winner {
                    assert!(
                        best_rank > 0,
                        "{start} : gain perdu après {plies} demi-coups"
                    );
                }
                // Parmi les coups du meilleur rang, celui qui remet le
                // compteur à zéro, ou la distance la plus courte.
                let mut choice = None;
                let mut choice_key = i32::MAX;
                for ranked in ranked.iter().filter(|ranked| ranked.rank == best_rank) {
                    let mv = ranked.mv;
                    board.make_move(mv);
                    let key = if board.halfmove_clock() == 0 {
                        -1
                    } else {
                        tables.probe_dtz(&mut board).unwrap().abs()
                    };
                    board.unmake_move(mv);
                    // Le gagnant presse, le perdant fait durer.
                    let key = if board.side_to_move() == winner {
                        key
                    } else {
                        -key
                    };
                    if key < choice_key {
                        choice_key = key;
                        choice = Some(mv);
                    }
                }
                board.make_move(choice.unwrap());
                plies += 1;
                if board.occupied().count_ones() == 2 {
                    panic!("{start} : il ne reste que les rois");
                }
            }
        }
    }
}

// --- Recherche avec les tables ------------------------------------------

/// Recherche de `fen` à la profondeur `depth` avec les tables, la règle des
/// 50 coups comptant ou non.
fn search_with(
    tables: &Arc<Tablebases>,
    fen: &str,
    depth: u32,
    rule50: bool,
) -> crate::search::SearchResult {
    let mut searcher = Searcher::with_hash_mb(16);
    searcher.set_tablebases(Some(Arc::clone(tables)));
    searcher.set_syzygy_settings(SyzygySettings {
        rule50,
        ..SyzygySettings::default()
    });
    let mut board = Board::from_fen(fen).unwrap();
    searcher.search(&mut board, depth)
}

#[test]
fn search_at_a_root_in_the_tables() {
    let Some(tables) = tables() else { return };
    let tables = Arc::new(tables);
    // Gagné : le verdict des tables, et un coup qui garde le gain.
    let fen = "8/8/8/4k3/8/8/8/R3K3 w - - 0 1";
    let result = search_with(&tables, fen, 8, true);
    assert_eq!(result.score, TB_WIN);
    assert!(result.tb_hits > 0);
    let mut board = Board::from_fen(fen).unwrap();
    board.make_move(result.best_move.unwrap());
    assert_eq!(tables.probe_wdl(&mut board), Some(Wdl::Loss));
    // Perdu, et nul.
    let result = search_with(&tables, "8/8/8/4k3/8/8/8/3QK3 b - - 0 1", 8, true);
    assert_eq!(result.score, -TB_WIN);
    let result = search_with(&tables, "8/8/8/4k3/8/8/8/2NNK3 w - - 0 1", 8, true);
    assert_eq!(result.score, DRAW);
}

#[test]
fn a_win_cancelled_by_the_fifty_move_rule_is_almost_a_draw() {
    let Some(tables) = tables() else { return };
    let tables = Arc::new(tables);
    // Treize demi-coups jusqu'au mat, mais le compteur des 50 coups en est
    // à 90 : la partie sera nulle avant.
    let fen = "8/8/8/4k3/8/8/8/3QK3 w - - 90 60";
    let result = search_with(&tables, fen, 8, true);
    assert!(result.score > 0 && result.score < 50, "{}", result.score);
    // Sans la règle des 50 coups, c'est un gain.
    let result = search_with(&tables, fen, 8, false);
    assert_eq!(result.score, TB_WIN);
}

#[test]
fn search_probes_the_tables_after_a_capture() {
    let Some(tables) = tables() else { return };
    let tables = Arc::new(tables);
    // Six pièces : avec les tables à 5 pièces, la racine n'y figure pas,
    // mais la prise de la dame mène à une finale gagnée qui y figure.
    let result = search_with(&tables, "3q3k/p7/8/8/8/8/8/2NQK3 w - - 0 1", 6, true);
    assert!(
        result.score > 0 && is_decisive(result.score),
        "{}",
        result.score
    );
    assert!(result.tb_hits > 0);
    if tables.max_pieces() < 6 {
        assert_eq!(result.best_move.unwrap().to_string(), "d1d8");
    }
}
