//! Évaluation statique d'une position.
//!
//! En v0.2, l'évaluation additionne deux termes :
//! - le **matériel** : pion 100, cavalier 320, fou 330, tour 500, dame 900
//!   (valeurs de la « Simplified Evaluation Function », voir [`psqt`]) ;
//! - la **position** des pièces, lue dans des tables (une valeur par case).
//!
//! Chaque terme a une valeur de milieu de partie et une valeur de finale ; les
//! deux sont interpolées selon la phase de jeu, mesurée par les pièces encore
//! sur l'échiquier (« tapered evaluation »). Seul le roi change de table selon
//! la phase : on évite ainsi le saut brutal qu'impose un critère « finale /
//! pas finale ».

mod psqt;

use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use crate::bitboard::squares;
use crate::board::Board;
use crate::types::{Color, PieceType};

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

/// Détail d'une évaluation, du point de vue des blancs (positif = avantage
/// blanc).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    /// Matériel des blancs moins celui des noirs.
    pub material: Value,
    /// Bonus de position des blancs moins ceux des noirs.
    pub positional: Score,
    /// Phase de jeu (voir [`game_phase`]).
    pub phase: i32,
    /// Évaluation finale : matériel + position interpolée selon la phase.
    pub value: Value,
}

/// Évaluation détaillée, du point de vue des blancs.
pub fn evaluate_detailed(board: &Board) -> Evaluation {
    let mut material = 0;
    let mut positional = Score::ZERO;
    for color in Color::ALL {
        let mut own_material = 0;
        let mut own_positional = Score::ZERO;
        for kind in PieceType::ALL {
            let bb = board.colored_pieces(color, kind);
            own_material += piece_value(kind) * bb.count_ones() as Value;
            for sq in squares(bb) {
                own_positional += psqt(color, kind, sq);
            }
        }
        if color == Color::White {
            material += own_material;
            positional += own_positional;
        } else {
            material -= own_material;
            positional -= own_positional;
        }
    }
    let phase = game_phase(board);
    Evaluation {
        material,
        positional,
        phase,
        value: material + positional.taper(phase),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// FEN de la position symétrique : rangées retournées et couleurs
    /// échangées (y compris le trait, les roques et la prise en passant).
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

    fn eval_fen(fen: &str) -> Value {
        evaluate(&Board::from_fen(fen).unwrap_or_else(|err| panic!("{fen} : {err}")))
    }

    #[test]
    fn startpos_is_balanced() {
        let board = Board::startpos();
        let detail = evaluate_detailed(&board);
        assert_eq!(detail.material, 0);
        assert_eq!(detail.positional, Score::ZERO);
        assert_eq!(detail.phase, MAX_PHASE);
        assert_eq!(evaluate(&board), 0);
    }

    #[test]
    fn evaluation_is_color_symmetric() {
        let fens = crate::perft::REFERENCE_POSITIONS
            .iter()
            .map(|position| position.fen)
            .chain([
                "4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1",
                "8/5k2/8/3K4/8/8/2P5/8 b - - 3 60",
                "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R w KQkq - 1 5",
            ]);
        for fen in fens {
            let mirrored = mirror_fen(fen);
            assert_eq!(eval_fen(fen), eval_fen(&mirrored), "{fen} / {mirrored}");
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
            game_phase(&Board::from_fen("4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3 w - - 0 1").unwrap()),
            0
        );
        // Une tour (2) et un cavalier (1) de chaque côté : phase 6.
        assert_eq!(
            game_phase(&Board::from_fen("r3k1n1/8/8/8/8/8/8/R3K1N1 w - - 0 1").unwrap()),
            6
        );
        // Sept dames blanches (phase 28) : la phase reste plafonnée.
        assert_eq!(
            game_phase(&Board::from_fen("k7/8/8/8/7Q/2Q3Q1/5Q2/1QQQK3 w - - 0 1").unwrap()),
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
    fn mirror_fen_helper() {
        assert_eq!(
            mirror_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b Kq e3 0 1"),
            "rnbqkbnr/pppp1ppp/8/4p3/8/8/PPPPPPPP/RNBQKBNR w Qk e6 0 1"
        );
    }
}
