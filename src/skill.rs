//! Niveaux de force : Prime joue moins bien sur demande, sans pour autant
//! jouer n'importe quoi.
//!
//! Au niveau 20 (par défaut), Prime joue de toute sa force. En dessous, sa
//! recherche est bridée et son coup tiré au sort parmi les meilleurs :
//!
//! - **profondeur** : au plus 1 + niveau demi-coups (la quiescence voit
//!   toujours la fin des échanges en cours) ;
//! - **candidats** : les 4 meilleurs coups, et davantage sous le niveau 10
//!   (jusqu'à 14 au niveau 0), cherchés comme autant de variantes
//!   ([`Limits::multipv`]) ;
//! - **tirage** : chaque candidat a une chance proportionnelle à
//!   `exp(-perte / T)`, sa perte étant son écart de score avec le meilleur.
//!   La « température » T va de 300 centipions au niveau 0 à une dizaine au
//!   niveau 19 : un coup qui perd T centipions sort e ≈ 2,7 fois moins souvent
//!   que le meilleur. Un mat vu est toujours joué ; un coup qui perd beaucoup
//!   n'est choisi qu'aux plus faibles niveaux.
//!
//! Le niveau peut être fractionnaire : l'option UCI `UCI_Elo` donne un niveau
//! entre deux niveaux entiers, d'après la force de chacun ([`ELO_OF_LEVEL`]).

use crate::eval::Value;
use crate::moves::Move;
use crate::rng::Rng;
use crate::search::{Limits, SearchResult};

/// Niveau de la pleine force.
pub const MAX_LEVEL: u32 = 20;

/// Force de chaque niveau entier, de 0 à 19, en points Elo sur l'échelle de
/// Stockfish 19 bridé (`UCI_Elo`), mesurée à 10 s plus 0,1 s par coup contre
/// Stockfish (et, sous son minimum de 1320, contre des niveaux plus forts de
/// Prime). Les niveaux 1, 3, 7 et 17 sont interpolés entre leurs voisins, et
/// la table est rendue croissante. Précision : environ ±80 Elo, davantage
/// pour les niveaux 0 à 4 (jusqu'à ±190).
pub const ELO_OF_LEVEL: [u32; MAX_LEVEL as usize] = [
    380, 580, 790, 910, 1040, 1150, 1350, 1490, 1630, 1730, 2180, 2360, 2590, 2680, 2740, 2750,
    2780, 2790, 2800, 2810,
];

/// Force du niveau le plus faible.
pub const MIN_ELO: u32 = ELO_OF_LEVEL[0];

/// Force du niveau bridé le plus fort.
pub const MAX_ELO: u32 = ELO_OF_LEVEL[MAX_LEVEL as usize - 1];

/// Nombre de candidats à partir du niveau 10.
const CANDIDATES: f32 = 4.0;

/// Température au niveau 0, et au-delà du niveau 19, en centipions.
const HOTTEST: f32 = 300.0;
const COLDEST: f32 = 10.0;

/// Niveau de force, entre 0 et [`MAX_LEVEL`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Skill {
    level: f32,
}

impl Skill {
    /// Pleine force.
    pub fn full() -> Skill {
        Skill {
            level: MAX_LEVEL as f32,
        }
    }

    /// Niveau entier `level`, ramené entre 0 et [`MAX_LEVEL`].
    pub fn level(level: u32) -> Skill {
        Skill {
            level: level.min(MAX_LEVEL) as f32,
        }
    }

    /// Niveau dont la force est `elo` points, ramenée entre [`MIN_ELO`] et
    /// [`MAX_ELO`] : entre deux niveaux entiers, au prorata de l'écart.
    pub fn from_elo(elo: u32) -> Skill {
        let elo = elo.clamp(MIN_ELO, MAX_ELO);
        let upper = ELO_OF_LEVEL
            .iter()
            .position(|&level_elo| level_elo >= elo)
            .unwrap_or(ELO_OF_LEVEL.len() - 1);
        let level = if upper == 0 {
            0.0
        } else {
            let (low, high) = (ELO_OF_LEVEL[upper - 1], ELO_OF_LEVEL[upper]);
            (upper - 1) as f32 + (elo - low) as f32 / (high - low) as f32
        };
        Skill { level }
    }

    /// Niveau, éventuellement fractionnaire.
    pub fn value(&self) -> f32 {
        self.level
    }

    /// Vrai à pleine force : rien n'est bridé.
    pub fn is_full(&self) -> bool {
        self.level >= MAX_LEVEL as f32
    }

    /// Profondeur maximale de la recherche, en demi-coups.
    pub fn max_depth(&self) -> u32 {
        1 + self.level as u32
    }

    /// Nombre de coups candidats.
    pub fn candidates(&self) -> usize {
        (CANDIDATES + (10.0 - self.level).max(0.0)).round() as usize
    }

    /// Température du tirage, en centipions : décroît du niveau 0 au niveau
    /// 20, plus vite aux bas niveaux.
    pub fn temperature(&self) -> f32 {
        let weakness = 1.0 - self.level / MAX_LEVEL as f32;
        COLDEST + (HOTTEST - COLDEST) * weakness * weakness
    }

    /// Bride les limites d'une recherche : profondeur plafonnée, et autant
    /// de variantes que de candidats. À pleine force, rien ne change.
    pub fn restrict(&self, limits: &mut Limits) {
        if self.is_full() {
            return;
        }
        let depth = self.max_depth();
        limits.depth = Some(limits.depth.map_or(depth, |limit| limit.min(depth)));
        limits.multipv = limits.multipv.max(self.candidates());
    }

    /// Coup à jouer d'après le résultat d'une recherche bridée par
    /// [`Skill::restrict`] : tiré au sort parmi ses variantes. À pleine
    /// force, ou sans plusieurs variantes, le meilleur coup.
    pub fn pick(&self, result: &SearchResult, rng: &mut Rng) -> Option<Move> {
        if self.is_full() || result.lines.len() < 2 {
            return result.best_move;
        }
        let best = result.lines[0].score;
        let weights: Vec<f32> = result
            .lines
            .iter()
            .map(|line| self.weight(best - line.score))
            .collect();
        let mut draw = rng.unit() * weights.iter().sum::<f32>();
        for (line, &weight) in result.lines.iter().zip(&weights) {
            if draw < weight {
                return line.pv.first().copied();
            }
            draw -= weight;
        }
        result.best_move
    }

    /// Poids d'un candidat qui perd `loss` centipions sur le meilleur.
    fn weight(&self, loss: Value) -> f32 {
        (-(loss.max(0) as f32) / self.temperature()).exp()
    }
}

impl Default for Skill {
    fn default() -> Skill {
        Skill::full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::search::{PvLine, Searcher, MATE};
    use std::time::Duration;

    /// Résultat fictif dont les variantes ont ces premiers coups et ces
    /// scores (déjà rangés).
    fn result(board: &Board, lines: &[(&str, Value)]) -> SearchResult {
        let lines: Vec<PvLine> = lines
            .iter()
            .map(|&(mv, score)| PvLine {
                score,
                pv: vec![board.parse_uci_move(mv).unwrap()],
            })
            .collect();
        SearchResult {
            best_move: lines[0].pv.first().copied(),
            score: lines[0].score,
            depth: 1,
            seldepth: 1,
            nodes: 0,
            elapsed: Duration::ZERO,
            hashfull: 0,
            tb_hits: 0,
            pv: lines[0].pv.clone(),
            lines,
        }
    }

    /// Nombre de tirages de chaque coup, sur `draws` tirages.
    fn counts(skill: Skill, result: &SearchResult, draws: usize) -> Vec<(String, usize)> {
        let mut rng = Rng::new(1);
        let mut counts: Vec<(String, usize)> = result
            .lines
            .iter()
            .map(|line| (line.pv[0].to_string(), 0))
            .collect();
        for _ in 0..draws {
            let mv = skill.pick(result, &mut rng).unwrap().to_string();
            counts.iter_mut().find(|(name, _)| *name == mv).unwrap().1 += 1;
        }
        counts
    }

    #[test]
    fn levels_grow_stronger() {
        let weakest = Skill::level(0);
        assert_eq!(weakest.max_depth(), 1);
        assert_eq!(weakest.candidates(), 14);
        assert_eq!(weakest.temperature(), HOTTEST);
        for level in 1..MAX_LEVEL {
            let (low, high) = (Skill::level(level - 1), Skill::level(level));
            assert_eq!(high.max_depth(), low.max_depth() + 1);
            assert!(high.candidates() <= low.candidates());
            assert!(high.temperature() < low.temperature());
            assert!(!high.is_full());
        }
        assert_eq!(Skill::level(10).candidates(), 4);
        assert_eq!(Skill::level(19).candidates(), 4);
        assert!(Skill::level(19).temperature() < 11.0);
        assert!(Skill::level(20).is_full());
        assert_eq!(Skill::level(99), Skill::full());
        assert_eq!(Skill::default(), Skill::full());
    }

    #[test]
    fn elo_gives_a_level_between_two_levels() {
        assert_eq!(Skill::from_elo(0).value(), 0.0);
        assert_eq!(Skill::from_elo(MIN_ELO).value(), 0.0);
        assert_eq!(Skill::from_elo(MAX_ELO).value(), 19.0);
        assert_eq!(Skill::from_elo(9999).value(), 19.0);
        assert!(!Skill::from_elo(9999).is_full());
        for level in 0..MAX_LEVEL {
            let elo = ELO_OF_LEVEL[level as usize];
            assert_eq!(Skill::from_elo(elo).value(), level as f32, "{elo}");
        }
        // À mi-chemin entre deux niveaux.
        let middle = (ELO_OF_LEVEL[7] + ELO_OF_LEVEL[8]) / 2;
        assert!((Skill::from_elo(middle).value() - 7.5).abs() < 0.01);
        // Les niveaux sont rangés par force.
        assert!(ELO_OF_LEVEL.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn restrict_caps_the_depth_and_asks_for_candidates() {
        let mut limits = Limits {
            depth: Some(12),
            ..Limits::default()
        };
        Skill::full().restrict(&mut limits);
        assert_eq!(limits.depth, Some(12));
        assert_eq!(limits.multipv, 0);
        Skill::level(5).restrict(&mut limits);
        assert_eq!(limits.depth, Some(6));
        assert_eq!(limits.multipv, 9);
        // Une limite plus stricte reste.
        let mut limits = Limits {
            depth: Some(2),
            multipv: 20,
            ..Limits::default()
        };
        Skill::level(5).restrict(&mut limits);
        assert_eq!((limits.depth, limits.multipv), (Some(2), 20));
        let mut limits = Limits::default();
        Skill::level(15).restrict(&mut limits);
        assert_eq!((limits.depth, limits.multipv), (Some(16), 4));
    }

    #[test]
    fn strong_levels_keep_to_the_best_moves() {
        let board = Board::startpos();
        let result = result(
            &board,
            &[("e2e4", 30), ("d2d4", 30), ("g1f3", -50), ("f2f3", -300)],
        );
        // Pleine force : toujours le meilleur.
        assert!(counts(Skill::full(), &result, 100)[0].1 == 100);
        // Niveau 19 : les deux meilleurs, à parts à peu près égales.
        let strong = counts(Skill::level(19), &result, 10_000);
        assert!(strong[0].1 > 4500 && strong[1].1 > 4500, "{strong:?}");
        assert!(strong[2].1 < 10 && strong[3].1 == 0, "{strong:?}");
        // Niveau 0 : tous sortent, dans l'ordre de leurs scores, comme
        // l'annonce la formule (à 2 % près).
        let weak = counts(Skill::level(0), &result, 10_000);
        let weights: Vec<f32> = [0, 0, 80, 330]
            .iter()
            .map(|&loss| Skill::level(0).weight(loss))
            .collect();
        let total: f32 = weights.iter().sum();
        for ((mv, count), weight) in weak.iter().zip(&weights) {
            let expected = 10_000.0 * weight / total;
            assert!((*count as f32 - expected).abs() < 200.0, "{mv} : {weak:?}");
        }
    }

    #[test]
    fn a_seen_mate_is_always_played() {
        let board = Board::from_fen("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1").unwrap();
        let result = result(&board, &[("d1d8", MATE - 1), ("d1d7", 540), ("g1f1", 520)]);
        assert_eq!(counts(Skill::level(0), &result, 1000)[0].1, 1000);
    }

    #[test]
    fn a_weak_search_plays_a_legal_candidate() {
        let mut searcher = Searcher::new();
        let skill = Skill::level(3);
        let mut limits = Limits::default();
        skill.restrict(&mut limits);
        let mut board = Board::startpos();
        let result = searcher.think(&mut board, &limits, |_| {});
        assert_eq!(result.depth, 4);
        assert_eq!(result.lines.len(), 11);
        let mut rng = Rng::new(3);
        for _ in 0..20 {
            let mv = skill.pick(&result, &mut rng).unwrap();
            assert!(result.lines.iter().any(|line| line.pv[0] == mv));
            assert!(board.legal_moves().contains(&mv));
        }
    }
}
