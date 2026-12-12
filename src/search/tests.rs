use super::*;
use crate::perft::REFERENCE_POSITIONS;
use std::sync::OnceLock;

fn board(fen: &str) -> Board {
    Board::from_fen(fen).unwrap_or_else(|err| panic!("{fen} : {err}"))
}

fn play(board: &mut Board, moves: &str) {
    for text in moves.split_whitespace() {
        let mv = board
            .parse_uci_move(text)
            .unwrap_or_else(|| panic!("coup illégal : {text}"));
        board.make_move(mv);
    }
}

fn search(fen: &str, depth: u32) -> SearchResult {
    classic().search(&mut board(fen), depth)
}

/// Moteur de recherche à l'évaluation classique. Les tests qui supposent une
/// évaluation sensée (matériel, pions) ne dépendent ainsi pas du réseau
/// intégré, qui change à chaque entraînement.
fn classic() -> Searcher {
    let mut searcher = Searcher::new();
    searcher.set_evaluator(Evaluator::Classic);
    searcher
}

/// Les évaluations avec lesquelles vérifier les propriétés de la recherche :
/// la classique, et un réseau aux poids tirés au hasard. Avec le réseau, la
/// recherche met à jour ses accumulateurs à chaque coup ; ses scores doivent
/// être ceux d'une évaluation entièrement recalculée.
fn evaluators() -> [Evaluator; 2] {
    static RANDOM_NETWORK: OnceLock<Network> = OnceLock::new();
    let net = RANDOM_NETWORK.get_or_init(|| Network::random(11));
    [Evaluator::Classic, Evaluator::Network(net)]
}

/// Recherche exacte : sans coup nul, ni réduction des coups tardifs, ni
/// élagage près de l'horizon, ni changement de profondeur (extension des
/// échecs, réduction des nœuds inconnus), et sans table de transposition si
/// `mb` vaut 0. Son score est celui du minimax.
fn exact_searcher(mb: usize, evaluator: Evaluator) -> Searcher {
    let mut searcher = pruning(mb, false, false);
    searcher.set_evaluator(evaluator);
    searcher
}

/// Recherche avec une table de `mb` Mo, et les élagages sélectifs choisis
/// (coup nul, réduction des coups tardifs). Les élagages près de l'horizon
/// et les changements de profondeur restent désactivés : d'autres tests les
/// vérifient à part.
fn pruning(mb: usize, null_move: bool, reductions: bool) -> Searcher {
    let mut searcher = Searcher::with_hash_mb(mb);
    searcher.set_evaluator(Evaluator::Classic);
    searcher.null_move_pruning = null_move;
    searcher.late_move_reductions = reductions;
    searcher.forward_pruning = false;
    searcher.extensions = false;
    searcher
}

fn best_move(result: &SearchResult) -> String {
    result
        .best_move
        .map(|mv| mv.to_string())
        .unwrap_or_default()
}

/// Règles communes à tous les nœuds de la référence : répétition, 50 coups,
/// mat et pat. `None` si la position doit être cherchée.
fn reference_rules(board: &Board, ply: usize, evaluator: Evaluator) -> Option<Value> {
    if ply > 0 && board.is_repetition() {
        return Some(DRAW);
    }
    let moves = board.legal_moves();
    if moves.is_empty() {
        return Some(if board.in_check() {
            mated_in(ply)
        } else {
            DRAW
        });
    }
    if ply > 0 && board.halfmove_clock() >= 100 {
        return Some(DRAW);
    }
    if ply >= MAX_PLY - 1 {
        return Some(evaluator.evaluate(board));
    }
    None
}

/// Référence sans élagage : négamax complet jusqu'à `depth`, puis quiescence
/// complète, avec l'évaluation `evaluator` entièrement recalculée à chaque
/// feuille. Compte les nœuds visités dans `nodes`.
fn minimax(
    board: &mut Board,
    depth: u32,
    ply: usize,
    nodes: &mut u64,
    evaluator: Evaluator,
) -> Value {
    if depth == 0 {
        return quiescence_minimax(board, ply, nodes, evaluator);
    }
    *nodes += 1;
    if let Some(score) = reference_rules(board, ply, evaluator) {
        return score;
    }
    let mut best = -INFINITY;
    for &mv in board.legal_moves().iter() {
        board.make_move(mv);
        best = best.max(-minimax(board, depth - 1, ply + 1, nodes, evaluator));
        board.unmake_move(mv);
    }
    best
}

/// Quiescence sans élagage : toutes les suites de prises et de promotions en
/// dame, le camp au trait pouvant toujours s'arrêter (sauf en échec).
fn quiescence_minimax(
    board: &mut Board,
    ply: usize,
    nodes: &mut u64,
    evaluator: Evaluator,
) -> Value {
    *nodes += 1;
    if let Some(score) = reference_rules(board, ply, evaluator) {
        return score;
    }
    let in_check = board.in_check();
    let mut best = if in_check {
        -INFINITY
    } else {
        evaluator.evaluate(board)
    };
    for &mv in board.legal_moves().iter() {
        if in_check || ordering::is_tactical(mv) {
            board.make_move(mv);
            best = best.max(-quiescence_minimax(board, ply + 1, nodes, evaluator));
            board.unmake_move(mv);
        }
    }
    best
}

/// Positions de comparaison avec le minimax, et profondeur maximale. Sans
/// élagage, la quiescence énumère toutes les suites de prises : son arbre
/// explose dès la profondeur 1 dans les positions riches en prises (Kiwipete,
/// positions 4 à 6). On s'en tient donc à des positions plus calmes.
const MINIMAX_POSITIONS: [(&str, u32); 6] = [
    (
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        2,
    ),
    ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4), // position 3
    ("4k3/8/4p3/3p4/8/8/8/3QK3 w - - 0 1", 4),        // pion défendu
    ("4k3/8/8/1p1q4/4P3/2N5/4B3/3QK3 w - - 0 1", 3),  // prises multiples
    ("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", 4),     // mat du couloir
    ("8/8/4k3/8/2pP4/8/4K3/8 b - d3 0 1", 4),         // prise en passant
];

#[test]
fn alpha_beta_matches_minimax() {
    // Sans table de transposition ni élagage sélectif, l'alpha-bêta (fenêtres
    // nulles comprises) trouve exactement le score du minimax (quiescence
    // comprise), quel que soit l'ordre des coups.
    for evaluator in evaluators() {
        for (fen, max_depth) in MINIMAX_POSITIONS {
            let mut board = board(fen);
            for depth in 1..=max_depth {
                let expected = minimax(&mut board, depth, 0, &mut 0, evaluator);
                let result = exact_searcher(0, evaluator).search(&mut board, depth);
                assert_eq!(
                    result.score, expected,
                    "{fen} à la profondeur {depth} ({evaluator:?})"
                );
                // Le coup choisi atteint bien ce score.
                let mv = result.best_move.expect("un coup légal existe");
                board.make_move(mv);
                let score = -minimax(&mut board, depth - 1, 1, &mut 0, evaluator);
                board.unmake_move(mv);
                assert_eq!(score, expected, "{fen} : {mv} ({evaluator:?})");
            }
        }
    }
}

#[test]
fn pruning_and_ordering_cut_the_tree() {
    let mut board = board(REFERENCE_POSITIONS[2].fen); // position 3
    let mut minimax_nodes = 0;
    minimax(&mut board, 4, 0, &mut minimax_nodes, Evaluator::Classic);
    // Sans table de transposition : alpha-bêta, fenêtres nulles, tri des
    // coups et meilleur coup de l'itération précédente en premier à la racine.
    let alpha_beta = exact_searcher(0, Evaluator::Classic)
        .search(&mut board, 4)
        .nodes;
    // Avec la table de transposition.
    let full = exact_searcher(16, Evaluator::Classic)
        .search(&mut board, 4)
        .nodes;
    assert!(
        alpha_beta * 10 < minimax_nodes,
        "{alpha_beta} contre {minimax_nodes}"
    );
    assert!(full < alpha_beta, "{full} contre {alpha_beta}");
}

#[test]
fn principal_variation_leads_to_the_score() {
    // La variante principale va jusqu'à une position calme, dont l'évaluation
    // statique est le score de la racine (au signe près, selon le camp au
    // trait). Avec ou sans table de transposition. Elle peut être plus courte
    // que la profondeur demandée : un nœud que la table ne connaît pas est
    // cherché moins profondément.
    for evaluator in evaluators() {
        for (fen, depth) in [
            (REFERENCE_POSITIONS[0].fen, 5),
            (REFERENCE_POSITIONS[1].fen, 4),
            (REFERENCE_POSITIONS[2].fen, 6),
            (REFERENCE_POSITIONS[6].fen, 4),
        ] {
            for mb in [0, 16] {
                let mut board = board(fen);
                let mut searcher = Searcher::with_hash_mb(mb);
                searcher.set_evaluator(evaluator);
                let result = searcher.search(&mut board, depth);
                assert!(
                    result.pv.len() * 2 >= depth as usize,
                    "{fen} : {:?}",
                    result.pv
                );
                for &mv in &result.pv {
                    assert!(board.legal_moves().contains(&mv), "{mv} illégal");
                    board.make_move(mv);
                }
                let leaf = evaluator.evaluate(&board);
                let expected = if result.pv.len() % 2 == 0 {
                    leaf
                } else {
                    -leaf
                };
                assert_eq!(
                    result.score, expected,
                    "{fen} (table de {mb} Mo, {evaluator:?})"
                );
            }
        }
    }
}

#[test]
fn search_restores_the_board() {
    for evaluator in evaluators() {
        for position in REFERENCE_POSITIONS {
            let mut board = board(position.fen);
            let before = board.clone();
            let mut searcher = Searcher::new();
            searcher.set_evaluator(evaluator);
            searcher.search(&mut board, 4);
            assert_eq!(board, before, "{}", position.name);
        }
    }
}

#[test]
fn the_network_is_the_default_evaluator() {
    assert!(matches!(Searcher::new().evaluator(), Evaluator::Network(_)));
    assert!(matches!(classic().evaluator(), Evaluator::Classic));
    // Avec le réseau intégré, la recherche va à son terme et rend un coup
    // légal.
    let mut board = Board::startpos();
    let result = Searcher::new().search(&mut board, 6);
    assert_eq!(result.depth, 6);
    assert!(board.legal_moves().contains(&result.best_move.unwrap()));
}

#[test]
fn quiescence_sees_the_recapture() {
    // Le pion d5 est défendu par e6 : Dxd5 perdrait la dame, ce qu'une
    // recherche à la profondeur 1 sans quiescence ne verrait pas.
    let result = search("4k3/8/4p3/3p4/8/8/8/3QK3 w - - 0 1", 1);
    assert_ne!(best_move(&result), "d1d5");
    assert!(result.score > 500, "{}", result.score);
}

#[test]
fn quiescence_resolves_exchanges() {
    // Après 1.e4 e5, la v0.3 annonçait +130 à la profondeur 5 en finissant
    // sur Cxe5, sans voir la reprise. Le score reste désormais modeste.
    let mut board = Board::startpos();
    play(&mut board, "e2e4 e7e5");
    let result = classic().search(&mut board, 5);
    assert!(result.score.abs() < 80, "{}", result.score);
}

#[test]
fn the_transposition_table_remembers_previous_searches() {
    // La seconde recherche profite de la première. Le gain reste modéré : les
    // nœuds coupés sans recherche (positions trop belles, coup nul) ne sont
    // pas enregistrés, et sont donc visités de nouveau.
    let mut searcher = classic();
    let first = searcher.search(&mut Board::startpos(), 8);
    let second = searcher.search(&mut Board::startpos(), 8);
    assert!(
        second.nodes * 4 < first.nodes * 3,
        "{} puis {}",
        first.nodes,
        second.nodes
    );
    // Une table vidée oublie tout.
    searcher.clear();
    assert_eq!(
        searcher.search(&mut Board::startpos(), 8).nodes,
        first.nodes
    );
}

#[test]
fn histories_are_kept_until_the_next_game() {
    // Après 1.e4, la recherche profite des historiques de la recherche
    // faite avant le coup, même sans la table de transposition.
    let mut after_e4 = Board::startpos();
    play(&mut after_e4, "e2e4");
    let fresh = classic().search(&mut after_e4.clone(), 8);
    let mut searcher = classic();
    searcher.search(&mut Board::startpos(), 8);
    searcher.tt.clear();
    let kept = searcher.search(&mut after_e4.clone(), 8);
    assert_ne!(kept.nodes, fresh.nodes);
    // Une nouvelle partie les oublie, avec la table.
    searcher.search(&mut Board::startpos(), 8);
    searcher.clear();
    assert_eq!(searcher.search(&mut after_e4.clone(), 8).nodes, fresh.nodes);
}

#[test]
fn each_thread_keeps_its_histories() {
    let mut searcher = classic();
    searcher.set_threads(3);
    searcher.search(&mut Board::startpos(), 6);
    assert_eq!(searcher.histories.len(), 3);
    searcher.set_threads(1);
    searcher.search(&mut Board::startpos(), 6);
    assert_eq!(searcher.histories.len(), 1);
    searcher.clear();
    assert!(searcher.histories.is_empty());
}

// --- Élagages sélectifs : coup nul et réduction des coups tardifs ------

#[test]
fn late_move_reductions_grow_slowly() {
    assert_eq!(late_move_reduction(3, 4, false), 1);
    assert_eq!(late_move_reduction(3, 4, true), 0);
    assert_eq!(late_move_reduction(20, 40, false), 5);
    // Il reste toujours au moins un demi-coup à chercher.
    assert_eq!(late_move_reduction(4, 63, false), 2);
    for depth in 1..=MAX_DEPTH {
        for number in 1..=100 {
            let reduction = late_move_reduction(depth, number, false);
            assert!(reduction <= depth.saturating_sub(2), "{depth} {number}");
            assert!(late_move_reduction(depth, number, true) <= reduction);
            assert!(reduction <= late_move_reduction(depth + 1, number, false));
            assert!(reduction <= late_move_reduction(depth, number + 1, false));
        }
    }
}

#[test]
fn selective_pruning_shrinks_the_tree() {
    // À profondeur égale, chacun des deux élagages réduit l'arbre, et les
    // deux ensemble bien davantage. Le coup nul n'est rentable qu'assez
    // profond : dans Kiwipete, très tactique, ses recherches échouent souvent
    // et il coûte plus qu'il ne rapporte à la profondeur 5 (pas à la 7).
    for (position, depth) in [(0, 6), (1, 7), (2, 9), (5, 6)] {
        let fen = REFERENCE_POSITIONS[position].fen;
        let nodes = |null_move, reductions| {
            let result = pruning(16, null_move, reductions).search(&mut board(fen), depth);
            assert!(board(fen)
                .legal_moves()
                .contains(&result.best_move.unwrap()));
            result.nodes
        };
        let exact = nodes(false, false);
        let null_move = nodes(true, false);
        let reductions = nodes(false, true);
        let both = nodes(true, true);
        let name = REFERENCE_POSITIONS[position].name;
        assert!(null_move < exact, "{name} : {null_move} contre {exact}");
        assert!(reductions < exact, "{name} : {reductions} contre {exact}");
        assert!(both * 2 < exact, "{name} : {both} contre {exact}");
    }
}

#[test]
fn forward_pruning_shrinks_the_tree() {
    // Les élagages près de l'horizon (positions trop belles, coups sans
    // espoir, coups tardifs, prises perdantes) réduisent nettement l'arbre à
    // profondeur égale, et la recherche rend toujours un coup légal.
    for (position, depth) in [(0, 8), (1, 6), (2, 10), (5, 7)] {
        let fen = REFERENCE_POSITIONS[position].fen;
        let nodes = |forward_pruning| {
            let mut searcher = pruning(16, true, true);
            searcher.forward_pruning = forward_pruning;
            let result = searcher.search(&mut board(fen), depth);
            assert!(board(fen)
                .legal_moves()
                .contains(&result.best_move.unwrap()));
            result.nodes
        };
        let without = nodes(false);
        let with = nodes(true);
        let name = REFERENCE_POSITIONS[position].name;
        assert!(with * 2 < without, "{name} : {with} contre {without}");
    }
}

#[test]
fn null_move_is_never_tried_without_pieces() {
    // Finale de pions, où le zugzwang est courant : la recherche est la même
    // avec ou sans élagage par coup nul.
    let fen = "8/5k2/3p2p1/p2P1p2/P4P2/4K1P1/8/8 w - - 0 1";
    let with = pruning(16, true, true).search(&mut board(fen), 12);
    let without = pruning(16, false, true).search(&mut board(fen), 12);
    assert_eq!(without_time(&with), without_time(&without));
    // Avec une pièce, le coup nul est bien tenté.
    let fen = "8/5k2/3p2p1/p2P1p2/P4P2/4K1P1/8/2B5 w - - 0 1";
    let with = pruning(16, true, true).search(&mut board(fen), 12);
    let without = pruning(16, false, true).search(&mut board(fen), 12);
    assert_ne!(with.nodes, without.nodes);
}

#[test]
fn mutual_zugzwang_is_seen() {
    // Trébuchet : chaque roi attaque le pion adverse et défend le sien. Le
    // camp au trait doit s'écarter et perdre son pion ; passer son tour l'en
    // dispenserait. (L'absence de coup nul en finale de pions est vérifiée
    // par `null_move_is_never_tried_without_pieces` : ce test-ci passerait
    // aussi sans elle, la position étant sur la variante principale.)
    for fen in [
        "8/8/8/2Kp4/3Pk3/8/8/8 w - - 0 1",
        "8/8/8/2Kp4/3Pk3/8/8/8 b - - 0 1",
    ] {
        let result = search(fen, 10);
        assert!(result.score < -50, "{fen} : {}", result.score);
    }
}

#[test]
fn finds_mate_in_one() {
    // Mat du couloir : Ta8#.
    let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1);
    assert_eq!(best_move(&result), "a1a8");
    assert_eq!(result.score, mate_in(1));
    assert_eq!(UciScore(result.score).to_string(), "mate 1");
}

#[test]
fn finds_mate_in_two() {
    // Roi et tour contre roi : Rb6 (seul refuge : Rb8), puis Th8#.
    let result = search("k7/8/2K5/8/8/8/8/7R w - - 0 1", 3);
    assert_eq!(result.score, mate_in(3));
    assert_eq!(UciScore(result.score).to_string(), "mate 2");
    // La variante principale se termine bien par un mat.
    let mut board = board("k7/8/2K5/8/8/8/8/7R w - - 0 1");
    for &mv in &result.pv {
        board.make_move(mv);
    }
    assert!(board.in_check() && board.legal_moves().is_empty());
}

#[test]
fn prefers_the_fastest_mate() {
    // À la profondeur 3, le mat en un reste préféré aux mats en deux.
    let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 3);
    assert_eq!(best_move(&result), "a1a8");
    assert_eq!(result.score, mate_in(1));
}

#[test]
fn sees_its_own_forced_mate() {
    // Seul coup des noirs : Rb8, suivi de Th8#.
    let result = search("k7/8/1K6/8/8/8/8/7R b - - 0 1", 2);
    assert_eq!(best_move(&result), "a8b8");
    assert_eq!(result.score, mated_in(2));
    assert_eq!(UciScore(result.score).to_string(), "mate -1");
}

#[test]
fn mated_and_stalemated_roots() {
    // Le mat le plus rapide (1.f3 e5 2.g4 Dh4#) : les blancs sont matés.
    let mated = search(
        "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
        3,
    );
    assert_eq!(mated.best_move, None);
    assert_eq!(mated.score, mated_in(0));
    assert!(mated.pv.is_empty());
    // Pat : aucun coup, nulle.
    let stalemate = search("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", 3);
    assert_eq!(stalemate.best_move, None);
    assert_eq!(stalemate.score, DRAW);
}

#[test]
fn wins_a_free_queen() {
    let result = search("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1", 2);
    assert_eq!(best_move(&result), "e4d5");
    assert!(result.score > 0);
}

#[test]
fn avoids_stalemating_the_opponent() {
    // Deux façons de prendre la tour : Dxf7 rend les noirs pat, Rxf7
    // garde la dame et gagne.
    let result = search("7k/5r2/6K1/8/8/8/5Q2/8 w - - 0 1", 2);
    assert_ne!(best_move(&result), "f2f7");
    assert!(result.score > 800, "{}", result.score);
}

#[test]
fn the_losing_side_claims_a_repetition() {
    // Les blancs, une dame de moins, peuvent reproduire la position de
    // départ en ramenant leur cavalier en g1.
    let start = "k7/8/8/8/8/8/q7/6NK b - - 0 1";
    let mut board = board(start);
    play(&mut board, "a2b2 g1f3 b2a2");
    let result = classic().search(&mut board, 2);
    assert_eq!(best_move(&result), "f3g1");
    assert_eq!(result.score, DRAW);

    // Sans cet historique, la même position est perdue.
    let fresh = classic().search(&mut Board::from_fen(&board.to_fen()).unwrap(), 2);
    assert!(fresh.score < -500, "{}", fresh.score);
}

#[test]
fn fifty_move_rule() {
    // Tout coup des blancs atteint le 100e demi-coup : nulle...
    let drawn = search("7k/8/8/8/8/8/8/1Q5K w - - 99 80", 2);
    assert_eq!(drawn.score, DRAW);
    let winning = search("7k/8/8/8/8/8/8/1Q5K w - - 0 80", 2);
    assert!(winning.score > 800, "{}", winning.score);
    // ... sauf un mat, qui l'emporte sur la règle.
    let mate = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 99 80", 1);
    assert_eq!(mate.score, mate_in(1));
}

#[test]
fn uci_scores() {
    assert_eq!(UciScore(0).to_string(), "cp 0");
    assert_eq!(UciScore(-153).to_string(), "cp -153");
    assert_eq!(UciScore(mate_in(1)).to_string(), "mate 1");
    assert_eq!(UciScore(mate_in(5)).to_string(), "mate 3");
    assert_eq!(UciScore(mated_in(2)).to_string(), "mate -1");
    assert_eq!(UciScore(mated_in(4)).to_string(), "mate -2");
    assert_eq!(UciScore(mated_in(0)).to_string(), "mate 0");
    assert!(is_mate_score(mated_in(0)) && !is_mate_score(MATE_BOUND - 1));
    // Gains et pertes selon les tables de finales : 20 000 centipions moins
    // leur distance en demi-coups, comme Stockfish.
    assert_eq!(UciScore(TB_WIN).to_string(), "cp 20000");
    assert_eq!(UciScore(TB_WIN - 3).to_string(), "cp 19997");
    assert_eq!(UciScore(-TB_WIN + 2).to_string(), "cp -19998");
    assert!(is_decisive(TB_WIN_BOUND) && is_decisive(mated_in(5)));
    assert!(!is_decisive(TB_WIN_BOUND - 1) && !is_mate_score(TB_WIN));
}

#[test]
fn tablebase_scores_of_the_root() {
    // Classement par le seul résultat (tables WDL) : un gain que la règle
    // des 50 coups annule vaut presque une nulle, sauf sans cette règle.
    let wdl = |rank| tablebase_score(rank, false, true);
    assert_eq!(wdl(MAX_DTZ), TB_WIN);
    assert_eq!(wdl(MAX_DTZ - 101), DRAW + 2);
    assert_eq!(wdl(0), DRAW);
    assert_eq!(wdl(-MAX_DTZ + 101), DRAW - 2);
    assert_eq!(wdl(-MAX_DTZ), -TB_WIN);
    assert_eq!(tablebase_score(MAX_DTZ - 101, false, false), TB_WIN);
    assert_eq!(tablebase_score(-MAX_DTZ + 101, false, false), -TB_WIN);

    // Classement par la distance (tables DTZ) : un gain sûr vaut TB_WIN ;
    // un gain annulé vaut de 1 à 49 centipions, d'autant plus que la
    // distance totale (compteur des 50 coups compris) est courte.
    let dtz = |rank| tablebase_score(rank, true, true);
    assert_eq!(dtz(MAX_DTZ), TB_WIN);
    assert_eq!(dtz(MAX_DTZ / 2 - 101), 49); // 101 demi-coups
    assert_eq!(dtz(MAX_DTZ / 2 - 150), 25);
    assert_eq!(dtz(MAX_DTZ / 2 - 1000), 1); // au moins 1 centipion
    assert_eq!(dtz(0), DRAW);
    assert_eq!(dtz(-MAX_DTZ / 2 + 101), -49);
    assert_eq!(dtz(-MAX_DTZ), -TB_WIN);
    // Sans la règle des 50 coups, tout gain est sûr.
    assert_eq!(tablebase_score(MAX_DTZ / 2 - 150, true, false), TB_WIN);
    assert_eq!(tablebase_score(-MAX_DTZ / 2 + 150, true, false), -TB_WIN);
}

// --- Recherche pilotée par des limites (`think`) ----------------------

fn think(fen: &str, limits: &Limits) -> (SearchResult, Vec<SearchResult>) {
    let mut reports = Vec::new();
    let result = classic().think(&mut board(fen), limits, |r| reports.push(r.clone()));
    (result, reports)
}

#[test]
fn think_reports_every_depth() {
    let limits = Limits {
        depth: Some(4),
        ..Limits::default()
    };
    let (result, reports) = think(REFERENCE_POSITIONS[0].fen, &limits);
    let depths: Vec<u32> = reports.iter().map(|r| r.depth).collect();
    assert_eq!(depths, [1, 2, 3, 4]);
    assert_eq!(&result, reports.last().unwrap());
    // Les nœuds s'additionnent d'une profondeur à l'autre.
    assert!(reports.windows(2).all(|pair| pair[0].nodes < pair[1].nodes));
    // Même résultat que `search` jusqu'à la même profondeur.
    let alone = classic().search(&mut board(REFERENCE_POSITIONS[0].fen), 4);
    assert_eq!((result.score, &result.pv), (alone.score, &alone.pv));
    assert_eq!(result.nodes, alone.nodes);
}

#[test]
fn an_interrupted_depth_counts_once_its_first_move_is_done() {
    // Nœuds à la fin de chaque profondeur, sans interruption.
    let limits = Limits {
        depth: Some(5),
        ..Limits::default()
    };
    let (_, reports) = think(REFERENCE_POSITIONS[0].fen, &limits);
    let after_depth_4 = reports[3].nodes;
    let after_depth_5 = reports[4].nodes;

    // Arrêt dès le premier nœud de la profondeur 5 : on garde la profondeur 4.
    let limits = Limits {
        nodes: Some(after_depth_4 + 1),
        ..Limits::default()
    };
    let (result, _) = think(REFERENCE_POSITIONS[0].fen, &limits);
    assert_eq!(without_time(&result), without_time(&reports[3]));

    // Arrêt juste avant la fin de la profondeur 5 : ses coups déjà cherchés
    // comptent.
    let limits = Limits {
        nodes: Some(after_depth_5 - 1),
        ..Limits::default()
    };
    let (result, partial_reports) = think(REFERENCE_POSITIONS[0].fen, &limits);
    assert_eq!(result.depth, 5);
    assert_eq!(
        without_time(&result),
        without_time(partial_reports.last().unwrap())
    );
    assert!(Board::startpos()
        .legal_moves()
        .contains(&result.best_move.unwrap()));
}

#[test]
fn think_stops_once_a_mate_is_established() {
    // Sans aucune limite, la recherche s'arrête au mat en deux.
    let (result, reports) = think("k7/8/2K5/8/8/8/8/7R w - - 0 1", &Limits::default());
    assert_eq!(result.depth, 3);
    assert_eq!(result.score, mate_in(3));
    assert_eq!(reports.len(), 3);
    // Aucun coup légal : une seule profondeur.
    let (result, _) = think("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", &Limits::default());
    assert_eq!((result.depth, result.best_move), (1, None));
}

#[test]
fn think_respects_the_node_limit() {
    // La profondeur 1 va toujours à son terme, même au-delà de la limite.
    let fen = REFERENCE_POSITIONS[1].fen;
    let depth_1 = classic().search(&mut board(fen), 1).nodes;
    for limit in [1_000, 50_000, 500_000] {
        let limits = Limits {
            nodes: Some(limit),
            ..Limits::default()
        };
        let (result, _) = think(fen, &limits);
        assert!(
            result.nodes <= limit.max(depth_1),
            "{} > {limit}",
            result.nodes
        );
        if limit < depth_1 {
            assert_eq!(result.depth, 1);
        }
        assert!(result.best_move.is_some());
    }
}

#[test]
fn the_node_limit_is_never_exceeded() {
    // L'arrêt peut tomber au milieu d'une recherche réduite ou en fenêtre
    // nulle : elle ne doit alors pas être reprise. Beaucoup de limites
    // voisines, pour tomber sur ces moments.
    for evaluator in evaluators() {
        for position in &REFERENCE_POSITIONS[..2] {
            let mut searcher = Searcher::new();
            searcher.set_evaluator(evaluator);
            let depth_1 = searcher.search(&mut board(position.fen), 1).nodes;
            for limit in (2_000..2_200).filter(|&limit| limit > depth_1) {
                let limits = Limits {
                    nodes: Some(limit),
                    ..Limits::default()
                };
                let result = searcher.think(&mut board(position.fen), &limits, |_| {});
                assert!(
                    result.nodes <= limit,
                    "{evaluator:?}, {}: {} > {limit}",
                    position.fen,
                    result.nodes
                );
            }
        }
    }
}

#[test]
fn think_respects_the_time_limits() {
    let limits = Limits {
        soft_time: Some(Duration::from_millis(50)),
        hard_time: Some(Duration::from_millis(100)),
        ..Limits::default()
    };
    let start = Instant::now();
    let (result, _) = think(REFERENCE_POSITIONS[1].fen, &limits);
    assert!(
        start.elapsed() < Duration::from_millis(600),
        "{:?}",
        start.elapsed()
    );
    assert!(result.best_move.is_some());
    // Délai nul : seule la profondeur 1, toujours terminée.
    let limits = Limits {
        soft_time: Some(Duration::ZERO),
        hard_time: Some(Duration::ZERO),
        ..Limits::default()
    };
    let (result, _) = think(REFERENCE_POSITIONS[1].fen, &limits);
    assert_eq!(result.depth, 1);
}

#[test]
fn think_obeys_the_stop_flag() {
    let mut searcher = classic();
    searcher.stop_flag().store(true, Ordering::SeqCst);
    let result = searcher.think(&mut Board::startpos(), &Limits::default(), |_| {});
    // L'arrêt était demandé d'avance : la profondeur 1 est tout de même
    // terminée, pour avoir un coup à jouer.
    assert_eq!(result.depth, 1);
    assert!(result.best_move.is_some());
    // `search` ignore l'ordre d'arrêt.
    assert_eq!(searcher.search(&mut Board::startpos(), 3).depth, 3);
}

#[test]
fn think_plays_a_forced_move_at_once() {
    // Un seul coup légal (Rb8) et une pendule : pas besoin de chercher.
    let fen = "k7/8/1K6/8/8/8/8/7R b - - 0 1";
    let limits = Limits {
        soft_time: Some(Duration::from_secs(10)),
        hard_time: Some(Duration::from_secs(30)),
        ..Limits::default()
    };
    let (result, _) = think(fen, &limits);
    assert_eq!(
        (result.depth, result.best_move.unwrap().to_string().as_str()),
        (1, "a8b8")
    );
}

#[test]
fn think_restricts_the_root_moves() {
    let mut board = Board::startpos();
    let a3 = board.parse_uci_move("a2a3").unwrap();
    let limits = Limits {
        depth: Some(3),
        search_moves: vec![a3],
        ..Limits::default()
    };
    let result = classic().think(&mut board, &limits, |_| {});
    assert_eq!(result.best_move, Some(a3));
    // Aucun coup légal dans la liste : tous les coups sont examinés, comme
    // sans restriction.
    let limits = Limits {
        depth: Some(3),
        search_moves: vec![Move::NULL],
        ..Limits::default()
    };
    let result = classic().think(&mut board, &limits, |_| {});
    let unrestricted = classic().search(&mut board, 3);
    assert_eq!(without_time(&result), without_time(&unrestricted));
    assert_ne!(result.best_move, Some(a3));
}

#[test]
fn uci_info_line() {
    let result = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1);
    let info = result.uci_info();
    assert!(
        info.starts_with("info depth 1 seldepth 1 score mate 1 nodes "),
        "{info}"
    );
    assert!(info.ends_with(" pv a1a8"), "{info}");
    let mated = search(
        "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
        1,
    );
    assert!(!mated.uci_info().contains("pv"));
}

/// Résultat sans son temps de recherche, pour comparer deux recherches.
fn without_time(result: &SearchResult) -> SearchResult {
    SearchResult {
        elapsed: Duration::ZERO,
        ..result.clone()
    }
}

// --- Recherche parallèle ------------------------------------------------

/// Moteur de recherche à `threads` fils.
fn parallel(threads: usize) -> Searcher {
    let mut searcher = classic();
    searcher.set_threads(threads);
    searcher
}

#[test]
fn the_number_of_threads_is_bounded() {
    let mut searcher = Searcher::new();
    assert_eq!(searcher.threads(), 1);
    searcher.set_threads(0);
    assert_eq!(searcher.threads(), 1);
    searcher.set_threads(10_000);
    assert_eq!(searcher.threads(), MAX_THREADS);
}

#[test]
fn several_threads_find_the_mates() {
    for threads in [2, 4, 8] {
        let mut searcher = parallel(threads);
        let fen = "k7/8/2K5/8/8/8/8/7R w - - 0 1";
        let result = searcher.search(&mut board(fen), 3);
        assert_eq!(result.score, mate_in(3), "{threads} fils");
        let mut line = board(fen);
        play(
            &mut line,
            &result
                .pv
                .iter()
                .map(Move::to_string)
                .collect::<Vec<_>>()
                .join(" "),
        );
        assert!(line.in_check() && line.legal_moves().is_empty());

        let result = searcher.search(&mut board("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1"), 5);
        assert_eq!(
            (best_move(&result).as_str(), result.score),
            ("a1a8", mate_in(1))
        );
    }
}

#[test]
fn several_threads_restore_the_board_and_give_a_legal_line() {
    for evaluator in evaluators() {
        for position in REFERENCE_POSITIONS {
            let mut board = board(position.fen);
            let before = board.clone();
            let mut searcher = parallel(4);
            searcher.set_evaluator(evaluator);
            let result = searcher.search(&mut board, 6);
            assert_eq!(board, before, "{}", position.name);
            assert_eq!(result.depth, 6, "{}", position.name);
            // La variante principale est celle du fil principal : une suite
            // de coups légaux, qui commence par le coup choisi.
            assert_eq!(result.pv.first().copied(), result.best_move);
            let mut line = board.clone();
            for &mv in &result.pv {
                assert!(line.legal_moves().contains(&mv), "{}", position.name);
                line.make_move(mv);
            }
        }
    }
}

#[test]
fn several_threads_obey_the_limits() {
    let fen = REFERENCE_POSITIONS[1].fen;
    // Profondeur : le fil principal rend compte de chacune.
    let limits = Limits {
        depth: Some(5),
        ..Limits::default()
    };
    let mut depths = Vec::new();
    let result = parallel(4).think(&mut board(fen), &limits, |r| depths.push(r.depth));
    assert_eq!(depths, [1, 2, 3, 4, 5]);
    assert_eq!(result.depth, 5);

    // Nœuds : la limite compte ceux de tous les fils. Les fils auxiliaires
    // publient leur compte avec retard : le total la dépasse un peu.
    let limit = 200_000;
    let limits = Limits {
        nodes: Some(limit),
        ..Limits::default()
    };
    let result = parallel(4).think(&mut board(fen), &limits, |_| {});
    assert!(result.nodes < 2 * limit, "{}", result.nodes);
    assert!(result.best_move.is_some());

    // Temps.
    let limits = Limits {
        soft_time: Some(Duration::from_millis(50)),
        hard_time: Some(Duration::from_millis(100)),
        ..Limits::default()
    };
    let start = Instant::now();
    let result = parallel(4).think(&mut board(fen), &limits, |_| {});
    assert!(
        start.elapsed() < Duration::from_millis(600),
        "{:?}",
        start.elapsed()
    );
    assert!(result.best_move.is_some());

    // Ordre d'arrêt donné d'avance : seule la profondeur 1, que le fil
    // principal termine toujours ; `search` l'ignore.
    let mut searcher = parallel(4);
    searcher.stop_flag().store(true, Ordering::SeqCst);
    let result = searcher.think(&mut Board::startpos(), &Limits::default(), |_| {});
    assert_eq!(result.depth, 1);
    assert!(result.best_move.is_some());
    assert_eq!(searcher.search(&mut Board::startpos(), 4).depth, 4);
}

#[test]
fn several_threads_stop_on_order() {
    // Recherche sans limite, arrêtée depuis un autre fil.
    let mut searcher = parallel(4);
    let stop = searcher.stop_flag();
    let start = Instant::now();
    let result = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(100));
            stop.store(true, Ordering::SeqCst);
        });
        searcher.think(&mut Board::startpos(), &Limits::default(), |_| {})
    });
    assert!(
        start.elapsed() < Duration::from_millis(1000),
        "{:?}",
        start.elapsed()
    );
    assert!(result.depth > 1);
    assert!(Board::startpos()
        .legal_moves()
        .contains(&result.best_move.unwrap()));
}

// --- Recherche à plusieurs variantes (MultiPV) ----------------------------

/// Recherche de `board` à la profondeur `depth`, avec `multipv` variantes.
fn search_lines(
    searcher: &mut Searcher,
    board: &mut Board,
    depth: u32,
    multipv: usize,
) -> SearchResult {
    let limits = Limits {
        depth: Some(depth),
        multipv,
        ..Limits::default()
    };
    searcher.think(board, &limits, |_| {})
}

#[test]
fn every_line_has_its_minimax_score() {
    // Sans table ni élagage, avec autant de variantes que de coups : chaque
    // variante a exactement le score du minimax de son premier coup, chaque
    // coup a sa variante, et les variantes vont de la meilleure à la moins
    // bonne.
    for evaluator in evaluators() {
        for (fen, max_depth) in MINIMAX_POSITIONS {
            let mut board = board(fen);
            let legal = board.legal_moves();
            let depth = max_depth.min(3);
            let result = search_lines(&mut exact_searcher(0, evaluator), &mut board, depth, 256);
            assert_eq!(result.lines.len(), legal.len(), "{fen}");
            assert_eq!(result.score, result.lines[0].score);
            assert_eq!(result.pv, result.lines[0].pv);
            for pair in result.lines.windows(2) {
                assert!(pair[0].score >= pair[1].score, "{fen} : {pair:?}");
            }
            let mut first_moves: Vec<Move> = result.lines.iter().map(|line| line.pv[0]).collect();
            for line in &result.lines {
                let mv = line.pv[0];
                board.make_move(mv);
                let expected = -minimax(&mut board, depth - 1, 1, &mut 0, evaluator);
                board.unmake_move(mv);
                assert_eq!(line.score, expected, "{fen} : {mv} ({evaluator:?})");
            }
            first_moves.sort_by_key(|mv| mv.to_string());
            first_moves.dedup();
            assert_eq!(first_moves.len(), legal.len(), "{fen}");
        }
    }
}

#[test]
fn several_lines_with_the_full_search() {
    // Recherche complète (table, élagages) : des variantes distinctes et
    // légales, rangées par score, la première étant le résultat.
    let mut board = Board::startpos();
    play(&mut board, "e2e4 e7e5 g1f3 b8c6");
    let result = search_lines(&mut classic(), &mut board, 6, 4);
    assert_eq!(result.lines.len(), 4);
    assert_eq!(result.best_move, Some(result.lines[0].pv[0]));
    assert_eq!(result.score, result.lines[0].score);
    for pair in result.lines.windows(2) {
        assert!(pair[0].score >= pair[1].score, "{pair:?}");
        assert_ne!(pair[0].pv[0], pair[1].pv[0]);
    }
    for line in &result.lines {
        let mut copy = board.clone();
        for &mv in &line.pv {
            assert!(copy.legal_moves().contains(&mv), "{line:?}");
            copy.make_move(mv);
        }
    }
    let firsts: Vec<Move> = result.lines.iter().map(|line| line.pv[0]).collect();
    for (index, mv) in firsts.iter().enumerate() {
        assert!(!firsts[index + 1..].contains(mv), "{firsts:?}");
    }
}

#[test]
fn no_more_lines_than_moves() {
    // Deux coups légaux : deux variantes, même si on en demande cinq. Une
    // seule variante demandée : la liste reste vide.
    let mut two_moves = board("7k/8/8/8/8/8/8/K6R b - - 0 1");
    let result = search_lines(&mut classic(), &mut two_moves, 4, 5);
    assert_eq!(result.lines.len(), 2);
    let result = search_lines(&mut classic(), &mut two_moves, 4, 1);
    assert!(result.lines.is_empty());
    // Maté : aucun coup, donc une seule « variante », vide : la liste reste
    // vide aussi.
    let mut mated = board("3R2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1");
    let result = search_lines(&mut classic(), &mut mated, 3, 3);
    assert_eq!(result.best_move, None);
    assert!(result.lines.is_empty());
}

#[test]
fn the_mate_comes_first() {
    // Le mat du couloir en tête, les autres coups ensuite. Le mat trouvé
    // n'arrête pas la recherche tant que les autres variantes n'en sont pas.
    let mut board = board("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
    let mut depths = Vec::new();
    let limits = Limits {
        depth: Some(4),
        multipv: 3,
        ..Limits::default()
    };
    classic().think(&mut board, &limits, |result| depths.push(result.depth));
    assert_eq!(depths, [1, 2, 3, 4]);
    let result = search_lines(&mut classic(), &mut board, 4, 3);
    assert_eq!(result.lines[0].pv[0].to_string(), "d1d8");
    assert_eq!(result.lines[0].score, MATE - 1);
    assert!(result.lines[1].score < MATE_BOUND);
}

#[test]
fn uci_lines_carry_their_rank() {
    let mut board = Board::startpos();
    let result = search_lines(&mut classic(), &mut board, 3, 3);
    let infos = result.uci_infos();
    assert_eq!(infos.len(), 3);
    for (index, info) in infos.iter().enumerate() {
        assert!(
            info.starts_with(&format!(
                "info depth 3 seldepth {} multipv {} score ",
                result.seldepth,
                index + 1
            )),
            "{info}"
        );
        let first = result.lines[index].pv[0].to_string();
        assert!(info.contains(&format!(" pv {first}")), "{info}");
    }
    // Une seule variante : la ligne habituelle, sans rang.
    let single = search_lines(&mut classic(), &mut board, 3, 1);
    assert_eq!(single.uci_infos(), vec![single.uci_info()]);
    assert!(!single.uci_info().contains("multipv"));
}
