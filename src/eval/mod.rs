//! Évaluation statique d'une position.
//!
//! L'évaluation additionne des termes calculés pour chaque camp, chacun avec
//! une valeur de milieu de partie et une valeur de finale :
//!
//! | terme                                              | module    | depuis |
//! |----------------------------------------------------|-----------|--------|
//! | matériel                                           | ce module | v0.2   |
//! | tables de position                                 | `psqt`    | v0.2   |
//! | structure de pions, pions passés                   | `pawns`   | v0.6   |
//! | mobilité, paire de fous, tours sur colonne ouverte | `pieces`  | v0.6   |
//! | sécurité du roi : bouclier de pions, attaques      | `king`    | v0.6   |
//!
//! Les deux valeurs sont interpolées selon la phase de jeu, mesurée par les
//! pièces encore sur l'échiquier (« tapered evaluation ») : on évite ainsi le
//! saut brutal qu'impose un critère « finale / pas finale ». Le module
//! `endgame` corrige enfin le résultat dans certaines finales : il le réduit
//! quand le camp qui mène ne peut pas gagner, ou difficilement, et il guide le
//! mat d'un roi seul. Ces corrections s'appliquent aussi à l'évaluation par le
//! réseau de neurones ([`with_endgame_knowledge`]).
//!
//! Les valeurs des termes ajoutés en v0.6 sont choisies à la main, sans
//! réglage automatique.

mod endgame;
mod king;
mod pawns;
mod pieces;
mod psqt;

use std::cmp::Ordering;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use crate::bitboard::{squares, Bitboard};
use crate::board::Board;
use crate::types::{Color, PieceType, Square};

pub use endgame::SCALE_NORMAL;
pub use psqt::psqt;

/// Une valeur en centipions (100 = un pion).
pub type Value = i32;

/// Valeur à deux composantes : milieu de partie (`mg`) et finale (`eg`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub mg: Value,
    pub eg: Value,
}

impl Score {
    pub const ZERO: Score = Score { mg: 0, eg: 0 };

    pub const fn new(mg: Value, eg: Value) -> Score {
        Score { mg, eg }
    }

    /// Interpole entre `mg` (phase [`MAX_PHASE`]) et `eg` (phase 0).
    #[inline]
    pub fn taper(self, phase: i32) -> Value {
        // La division tronque vers zéro : le résultat est exactement opposé
        // pour une position et sa symétrique couleurs inversées.
        (self.mg * phase + self.eg * (MAX_PHASE - phase)) / MAX_PHASE
    }
}

impl Add for Score {
    type Output = Score;
    #[inline]
    fn add(self, rhs: Score) -> Score {
        Score::new(self.mg + rhs.mg, self.eg + rhs.eg)
    }
}

impl AddAssign for Score {
    #[inline]
    fn add_assign(&mut self, rhs: Score) {
        *self = *self + rhs;
    }
}

impl Sub for Score {
    type Output = Score;
    #[inline]
    fn sub(self, rhs: Score) -> Score {
        Score::new(self.mg - rhs.mg, self.eg - rhs.eg)
    }
}

impl SubAssign for Score {
    #[inline]
    fn sub_assign(&mut self, rhs: Score) {
        *self = *self - rhs;
    }
}

impl Neg for Score {
    type Output = Score;
    #[inline]
    fn neg(self) -> Score {
        Score::new(-self.mg, -self.eg)
    }
}

impl Mul<Value> for Score {
    type Output = Score;
    #[inline]
    fn mul(self, rhs: Value) -> Score {
        Score::new(self.mg * rhs, self.eg * rhs)
    }
}

/// Valeur matérielle de chaque type de pièce, dans l'ordre de
/// [`PieceType::index`]. Le roi compte pour 0 : les deux rois sont toujours
/// présents, leur valeur s'annulerait.
pub const PIECE_VALUES: [Value; 6] = [100, 320, 330, 500, 900, 0];

/// Valeur matérielle d'un type de pièce.
#[inline]
pub fn piece_value(kind: PieceType) -> Value {
    PIECE_VALUES[kind.index()]
}

/// Poids de chaque type de pièce dans le calcul de la phase de jeu.
const PHASE_WEIGHTS: [i32; 6] = [0, 1, 1, 2, 4, 0];

/// Phase de la position initiale : 4 pièces mineures, 4 tours, 2 dames.
pub const MAX_PHASE: i32 = 24;

/// Phase de jeu, de [`MAX_PHASE`] (toutes les pièces sont là : milieu de
/// partie) à 0 (il ne reste que les rois et les pions : finale). Une position
/// avec des promotions est plafonnée à [`MAX_PHASE`].
pub fn game_phase(board: &Board) -> i32 {
    let phase: i32 = PieceType::ALL
        .iter()
        .map(|&kind| PHASE_WEIGHTS[kind.index()] * board.pieces(kind).count_ones() as i32)
        .sum();
    phase.min(MAX_PHASE)
}

/// Détail d'une évaluation, terme par terme, du point de vue des blancs
/// (positif = avantage blanc) : chaque terme est la valeur des blancs moins
/// celle des noirs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    /// Matériel ; il ne dépend pas de la phase de jeu.
    pub material: Value,
    /// Tables de position.
    pub psqt: Score,
    /// Pions doublés, isolés et arriérés.
    pub pawn_structure: Score,
    /// Pions passés.
    pub passed_pawns: Score,
    /// Mobilité des cavaliers, fous, tours et dames.
    pub mobility: Score,
    /// Paire de fous, tours sur colonne ouverte ou demi-ouverte.
    pub pieces: Score,
    /// Sécurité du roi : bouclier de pions, attaques adverses sur sa zone.
    pub king_safety: Score,
    /// Phase de jeu (voir [`game_phase`]).
    pub phase: i32,
    /// Facteur d'échelle de la finale, sur [`SCALE_NORMAL`] : 0 quand le camp
    /// qui mène ne peut pas gagner (roi et pièce mineure contre roi…), moins
    /// de [`SCALE_NORMAL`] quand il gagne difficilement.
    pub scale: i32,
    /// Bonus « mop-up » pour mater un roi seul.
    pub mop_up: Value,
    /// Évaluation finale : somme des termes interpolée selon la phase,
    /// multipliée par le facteur d'échelle, plus le mop-up.
    pub value: Value,
}

impl Evaluation {
    /// Somme des termes, avant interpolation selon la phase.
    pub fn total(&self) -> Score {
        Score::new(self.material, self.material)
            + self.psqt
            + self.pawn_structure
            + self.passed_pawns
            + self.mobility
            + self.pieces
            + self.king_safety
    }
}

/// Termes d'un camp, de son propre point de vue.
struct SideTerms {
    material: Value,
    psqt: Score,
    pawns: pawns::PawnTerms,
    pieces: pieces::PieceTerms,
    shelter: Score,
}

fn side_terms(board: &Board, us: Color) -> SideTerms {
    let mut material = 0;
    let mut positional = Score::ZERO;
    for kind in PieceType::ALL {
        let bb = board.colored_pieces(us, kind);
        material += piece_value(kind) * bb.count_ones() as Value;
        for sq in squares(bb) {
            positional += psqt(us, kind, sq);
        }
    }
    SideTerms {
        material,
        psqt: positional,
        pawns: pawns::evaluate(board, us),
        pieces: pieces::evaluate(board, us),
        shelter: king::shelter(board, us),
    }
}

/// Évaluation détaillée, du point de vue des blancs.
pub fn evaluate_detailed(board: &Board) -> Evaluation {
    let white = side_terms(board, Color::White);
    let black = side_terms(board, Color::Black);
    let mut detail = Evaluation {
        material: white.material - black.material,
        psqt: white.psqt - black.psqt,
        pawn_structure: white.pawns.structure - black.pawns.structure,
        passed_pawns: white.pawns.passed - black.pawns.passed,
        mobility: white.pieces.mobility - black.pieces.mobility,
        pieces: white.pieces.bonus - black.pieces.bonus,
        // L'attaque d'un camp sur le roi adverse compte contre ce roi.
        king_safety: (white.shelter - black.pieces.king_attack)
            - (black.shelter - white.pieces.king_attack),
        phase: game_phase(board),
        scale: SCALE_NORMAL,
        mop_up: endgame::mop_up(board, Color::White) - endgame::mop_up(board, Color::Black),
        value: 0,
    };
    let tapered = detail.total().taper(detail.phase);
    // Le facteur d'échelle se calcule pour le camp qui mène.
    if tapered > 0 {
        detail.scale = endgame::scale_factor(board, Color::White);
    } else if tapered < 0 {
        detail.scale = endgame::scale_factor(board, Color::Black);
    }
    // Division tronquée vers zéro : le résultat reste exactement opposé pour
    // la position symétrique.
    detail.value = tapered * detail.scale / SCALE_NORMAL + detail.mop_up;
    detail
}

/// Évaluation de la position du point de vue du camp au trait (positif = le
/// camp au trait est mieux), comme l'attend la recherche négamax.
pub fn evaluate(board: &Board) -> Value {
    let value = evaluate_detailed(board).value;
    match board.side_to_move() {
        Color::White => value,
        Color::Black => -value,
    }
}

/// Applique les connaissances de finale du module `endgame` à une évaluation
/// venue d'ailleurs (le réseau de neurones), du point de vue du camp au trait,
/// que calcule `value`. Comme la somme des termes classiques, elle est
/// multipliée par le facteur d'échelle du camp qui mène : 0 quand il ne peut
/// pas gagner. Contre un roi seul que l'autre camp peut mater, l'évaluation
/// classique, qui sait conduire le mat, la remplace : `value` n'est alors pas
/// appelée.
pub fn with_endgame_knowledge(board: &Board, value: impl FnOnce() -> Value) -> Value {
    let us = board.side_to_move();
    if endgame::can_mate_bare_king(board, us) || endgame::can_mate_bare_king(board, !us) {
        return evaluate(board);
    }
    let value = value();
    let scale = match value.cmp(&0) {
        Ordering::Greater => endgame::scale_factor(board, us),
        Ordering::Less => endgame::scale_factor(board, !us),
        Ordering::Equal => SCALE_NORMAL,
    };
    value * scale / SCALE_NORMAL
}

// ---------------------------------------------------------------------------
// Outils communs aux termes
// ---------------------------------------------------------------------------

/// Rangées strictement devant la rangée `rank`, du point de vue de `color`.
#[inline]
fn forward_ranks(color: Color, rank: u8) -> Bitboard {
    match color {
        Color::White if rank < 7 => u64::MAX << (8 * (rank + 1)),
        Color::Black if rank > 0 => u64::MAX >> (8 * (8 - rank)),
        _ => 0,
    }
}

/// Rangée de `sq` vue du camp `color` : 0 pour sa première rangée, 7 pour la
/// dernière.
#[inline]
fn relative_rank(color: Color, sq: Square) -> usize {
    match color {
        Color::White => sq.rank() as usize,
        Color::Black => 7 - sq.rank() as usize,
    }
}

/// Distance entre deux cases en coups de roi.
#[inline]
fn distance(a: Square, b: Square) -> Value {
    let files = (a.file() as Value - b.file() as Value).abs();
    let ranks = (a.rank() as Value - b.rank() as Value).abs();
    files.max(ranks)
}

/// FEN de la position symétrique : rangées retournées et couleurs échangées
/// (y compris le trait, les roques et la prise en passant). Sert aux tests de
/// symétrie de tous les termes.
#[cfg(test)]
fn mirror_fen(fen: &str) -> String {
    let fields: Vec<&str> = fen.split_whitespace().collect();
    let swap_case = |c: char| {
        if c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c.to_ascii_uppercase()
        }
    };
    let placement: Vec<String> = fields[0]
        .split('/')
        .rev()
        .map(|rank| rank.chars().map(swap_case).collect())
        .collect();
    let side = if fields[1] == "w" { "b" } else { "w" };
    let castling: String = if fields[2] == "-" {
        "-".to_string()
    } else {
        // Ordre canonique « KQkq » une fois les couleurs échangées.
        let swapped: String = fields[2].chars().map(swap_case).collect();
        "KQkq".chars().filter(|&c| swapped.contains(c)).collect()
    };
    let ep = match fields[3] {
        "-" => "-".to_string(),
        square => {
            let file = &square[..1];
            let rank = if &square[1..] == "3" { "6" } else { "3" };
            format!("{file}{rank}")
        }
    };
    format!(
        "{} {side} {castling} {ep} {}",
        placement.join("/"),
        fields[4..].join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(fen: &str) -> Board {
        Board::from_fen(fen).unwrap_or_else(|err| panic!("{fen} : {err}"))
    }

    fn eval_fen(fen: &str) -> Value {
        evaluate(&board(fen))
    }

    /// Positions variées : ouvertures, milieux de partie, finales qui
    /// sollicitent chacun des termes.
    const POSITIONS: [&str; 12] = [
        "4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1",
        "8/5k2/8/3K4/8/8/2P5/8 b - - 3 60",
        "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R w KQkq - 1 5",
        // Attaque sur le roi noir roqué.
        "r1bq1rk1/ppp2ppp/2n5/3np1N1/2B5/8/PPPP1PPP/RNBQK2R w KQ - 0 7",
        // Pions doublés, isolés, arriérés et passés.
        "4k3/1p3pp1/p2p4/3P4/2P2P1p/P7/6PP/4K3 w - - 0 30",
        // Tours sur colonnes ouvertes, paire de fous contre fou et cavalier.
        "2r2rk1/pp3ppp/2n1b3/8/8/2B3P1/PP2PPBP/R4RK1 w - - 0 18",
        // Fous de couleurs opposées.
        "4k3/5p2/8/3b4/8/2B5/5PP1/6K1 w - - 0 40",
        // Tour contre fou, sans pion.
        "8/8/3k4/8/2b5/8/8/R3K3 w - - 0 1",
        // Mat à donner : dame, fou et cavalier, deux cavaliers.
        "8/8/8/3k4/8/8/7Q/4K3 b - - 0 1",
        "8/8/8/4k3/8/8/8/2N1KB2 w - - 0 1",
        "8/8/8/4k3/8/8/8/1N2K1N1 w - - 0 1",
        // Roi et fou contre roi et pion.
        "8/8/3k4/8/8/2p5/8/3BK3 w - - 0 1",
    ];

    #[test]
    fn startpos_is_balanced() {
        let detail = evaluate_detailed(&Board::startpos());
        assert_eq!(detail.material, 0);
        assert_eq!(detail.total(), Score::ZERO);
        assert_eq!(detail.phase, MAX_PHASE);
        assert_eq!(detail.scale, SCALE_NORMAL);
        assert_eq!(detail.mop_up, 0);
        assert_eq!(detail.value, 0);
        assert_eq!(evaluate(&Board::startpos()), 0);
    }

    #[test]
    fn evaluation_is_color_symmetric() {
        let fens = crate::perft::REFERENCE_POSITIONS
            .iter()
            .map(|position| position.fen)
            .chain(POSITIONS);
        for fen in fens {
            let mirrored = mirror_fen(fen);
            assert_eq!(eval_fen(fen), eval_fen(&mirrored), "{fen} / {mirrored}");
        }
    }

    #[test]
    fn every_term_is_color_symmetric() {
        // Terme par terme : la position symétrique donne des valeurs opposées.
        let fens = crate::perft::REFERENCE_POSITIONS
            .iter()
            .map(|position| position.fen)
            .chain(POSITIONS);
        for fen in fens {
            let detail = evaluate_detailed(&board(fen));
            let mirror = evaluate_detailed(&board(&mirror_fen(fen)));
            assert_eq!(detail.material, -mirror.material, "{fen}");
            assert_eq!(detail.psqt, -mirror.psqt, "{fen}");
            assert_eq!(detail.pawn_structure, -mirror.pawn_structure, "{fen}");
            assert_eq!(detail.passed_pawns, -mirror.passed_pawns, "{fen}");
            assert_eq!(detail.mobility, -mirror.mobility, "{fen}");
            assert_eq!(detail.pieces, -mirror.pieces, "{fen}");
            assert_eq!(detail.king_safety, -mirror.king_safety, "{fen}");
            assert_eq!(detail.phase, mirror.phase, "{fen}");
            assert_eq!(detail.scale, mirror.scale, "{fen}");
            assert_eq!(detail.mop_up, -mirror.mop_up, "{fen}");
            assert_eq!(detail.value, -mirror.value, "{fen}");
        }
    }

    #[test]
    fn evaluation_is_relative_to_the_side_to_move() {
        // Mêmes pièces, trait différent : évaluations opposées.
        let white = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R w KQkq - 1 5";
        let black = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R b KQkq - 1 5";
        assert_eq!(eval_fen(white), -eval_fen(black));
        assert_ne!(eval_fen(white), 0);
    }

    #[test]
    fn material_dominates() {
        // Dame noire de plus : environ -900 pour les blancs, +900 pour les noirs.
        let white_to_move = eval_fen("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1");
        assert!(white_to_move < -700, "{white_to_move}");
        let black_to_move = eval_fen("4k3/8/8/3q4/4P3/8/8/4K3 b - - 0 1");
        assert_eq!(black_to_move, -white_to_move);
    }

    #[test]
    fn game_phase_follows_material() {
        assert_eq!(game_phase(&Board::startpos()), MAX_PHASE);
        assert_eq!(
            game_phase(&board("4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3 w - - 0 1")),
            0
        );
        // Une tour (2) et un cavalier (1) de chaque côté : phase 6.
        assert_eq!(game_phase(&board("r3k1n1/8/8/8/8/8/8/R3K1N1 w - - 0 1")), 6);
        // Sept dames blanches (phase 28) : la phase reste plafonnée.
        assert_eq!(
            game_phase(&board("k7/8/8/8/7Q/2Q3Q1/5Q2/1QQQK3 w - - 0 1")),
            MAX_PHASE
        );
    }

    #[test]
    fn king_shelters_in_the_middlegame_and_centralises_in_the_endgame() {
        // Milieu de partie : le roi roqué vaut mieux qu'un roi au centre.
        let castled = "r1bq1rk1/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQ1RK1 w - - 6 6";
        let exposed = "r1bq1rk1/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPPKPPP/R1BQ1R2 w - - 6 6";
        assert!(eval_fen(castled) > eval_fen(exposed));
        // Finale de pions : le roi centralisé vaut mieux qu'un roi au bord.
        let central = "4k3/pp6/8/8/4K3/8/PP6/8 w - - 0 40";
        let corner = "4k3/pp6/8/8/8/8/PP6/7K w - - 0 40";
        assert!(eval_fen(central) > eval_fen(corner) + 50);
    }

    #[test]
    fn endgame_knowledge_completes_another_evaluation() {
        // Hors des finales particulières, la valeur passe telle quelle.
        assert_eq!(with_endgame_knowledge(&Board::startpos(), || 24), 24);
        assert_eq!(with_endgame_knowledge(&Board::startpos(), || -24), -24);
        // Roi et cavalier contre roi : nulle, quel que soit le camp avantagé.
        let knight = board("8/8/4k3/8/8/3K4/8/6N1 w - - 0 1");
        assert_eq!(with_endgame_knowledge(&knight, || 364), 0);
        assert_eq!(with_endgame_knowledge(&knight, || -364), 0);
        // Fous de couleurs opposées : moitié moins.
        let bishops = board("4k3/5p2/8/3b4/8/2B5/5PP1/6K1 w - - 0 40");
        assert_eq!(with_endgame_knowledge(&bishops, || 142), 71);
        // Un roi seul contre de quoi le mater : l'évaluation classique, quel
        // que soit le camp au trait.
        for fen in [
            "k7/8/8/8/8/8/8/2N1KB2 b - - 0 1",
            "8/8/8/4k3/8/8/8/2N1KB2 w - - 0 1",
            "8/8/8/3k4/8/8/7Q/4K3 b - - 0 1",
            "8/8/8/4K3/8/8/8/r3k3 w - - 0 1",
        ] {
            let position = board(fen);
            // Le réseau n'est même pas consulté.
            let value = with_endgame_knowledge(&position, || unreachable!("{fen}"));
            assert_eq!(value, evaluate(&position));
        }

        // La position symétrique est corrigée de la même façon.
        let fens = crate::perft::REFERENCE_POSITIONS
            .iter()
            .map(|position| position.fen)
            .chain(POSITIONS);
        for fen in fens {
            let mirrored = mirror_fen(fen);
            for value in [-500, -1, 0, 1, 500] {
                assert_eq!(
                    with_endgame_knowledge(&board(fen), || value),
                    with_endgame_knowledge(&board(&mirrored), || value),
                    "{fen} / {mirrored}, {value}"
                );
            }
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(
            forward_ranks(Color::White, 0),
            !crate::bitboard::RANK_1,
            "devant la 1re rangée"
        );
        assert_eq!(forward_ranks(Color::White, 6), crate::bitboard::RANK_8);
        assert_eq!(forward_ranks(Color::White, 7), 0);
        assert_eq!(forward_ranks(Color::Black, 1), crate::bitboard::RANK_1);
        assert_eq!(forward_ranks(Color::Black, 7), !crate::bitboard::RANK_8);
        assert_eq!(forward_ranks(Color::Black, 0), 0);
        assert_eq!(relative_rank(Color::White, Square::E2), 1);
        assert_eq!(relative_rank(Color::Black, Square::E7), 1);
        assert_eq!(distance(Square::A1, Square::H8), 7);
        assert_eq!(distance(Square::E4, Square::F6), 2);
        assert_eq!(distance(Square::C3, Square::C3), 0);
    }

    #[test]
    fn mirror_fen_helper() {
        assert_eq!(
            mirror_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b Kq e3 0 1"),
            "rnbqkbnr/pppp1ppp/8/4p3/8/8/PPPPPPPP/RNBQKBNR w Qk e6 0 1"
        );
    }
}
