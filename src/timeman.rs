//! Gestion du temps : combien de temps consacrer au coup à jouer.
//!
//! Le budget d'un coup a deux bornes :
//! - **souple** : passé ce délai, la recherche ne commence pas de nouvelle
//!   profondeur ;
//! - **ferme** : passé ce délai, la profondeur en cours est interrompue.
//!
//! Chaque profondeur coûte nettement plus que toutes les précédentes réunies.
//! La borne souple vaut donc la moitié du temps visé : une profondeur commencée
//! juste avant a une chance raisonnable de finir avant la borne ferme. Une
//! profondeur interrompue n'est pas forcément perdue : dès que son premier coup
//! (le meilleur de la profondeur précédente) a été cherché, le meilleur coup
//! qu'elle a trouvé est retenu (voir [`crate::search`]).
//!
//! Avec une pendule, la borne souple s'adapte au déroulement de la recherche
//! ([`soft_scale`]) : un meilleur coup qui ne change plus d'une profondeur à
//! l'autre laisse s'arrêter plus tôt, un meilleur coup qui change ou un score
//! qui baisse font chercher plus longtemps. Le temps gagné sur les coups
//! évidents sert aux positions difficiles. La borne ferme ne bouge pas.

use std::time::Duration;

/// Nombre de coups restant à jouer supposé quand la cadence ne le précise pas
/// (partie « au K.O. », avec ou sans incrément).
const DEFAULT_MOVES_TO_GO: u32 = 30;

/// Temps alloué à un coup.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TimeBudget {
    /// Passé ce délai, aucune nouvelle profondeur n'est commencée.
    pub soft: Duration,
    /// Passé ce délai, la recherche est interrompue.
    pub hard: Duration,
    /// La borne souple s'adapte à la recherche (voir [`soft_scale`]) : vrai
    /// pour un budget tiré de la pendule, faux pour un temps fixe.
    pub adaptive: bool,
}

impl TimeBudget {
    /// Le plus contraignant de deux budgets, borne par borne ; adaptable
    /// seulement si les deux le sont.
    pub fn min(self, other: TimeBudget) -> TimeBudget {
        TimeBudget {
            soft: self.soft.min(other.soft),
            hard: self.hard.min(other.hard),
            adaptive: self.adaptive && other.adaptive,
        }
    }
}

/// Facteur de la borne souple selon la stabilité du meilleur coup.
/// `STABILITY_SCALE[n]` : le même meilleur coup depuis `n` profondeurs
/// achevées (0 : il vient de changer), 4 et plus comptant comme 4.
const STABILITY_SCALE: [f64; 5] = [2.0, 1.4, 1.1, 0.9, 0.75];

/// Facteur de la borne souple d'un coup : `stability` profondeurs achevées
/// de suite avec le même meilleur coup, et un score qui a baissé de
/// `score_drop` centipions depuis la profondeur précédente (négatif s'il a
/// monté). Une baisse d'un pion compte pour 50 % de temps en plus, une
/// hausse fait gagner jusqu'à 20 %.
pub fn soft_scale(stability: u32, score_drop: i32) -> f64 {
    let stability = STABILITY_SCALE[(stability as usize).min(STABILITY_SCALE.len() - 1)];
    let drop = (1.0 + f64::from(score_drop) / 200.0).clamp(0.8, 1.5);
    stability * drop
}

/// Budget d'un coup quand il reste `time` à la pendule, avec un incrément
/// `increment` par coup et, si la cadence le précise, `moves_to_go` coups avant
/// le prochain contrôle de temps. `overhead` est mis de côté pour la latence de
/// l'interface (option UCI « Move Overhead »).
pub fn clock_budget(
    time: Duration,
    increment: Duration,
    moves_to_go: Option<u32>,
    overhead: Duration,
) -> TimeBudget {
    let available = time.saturating_sub(overhead);
    let moves_to_go = moves_to_go.unwrap_or(DEFAULT_MOVES_TO_GO).max(1);
    // Une part égale du temps restant, plus l'essentiel de l'incrément (qui
    // sera crédité après le coup).
    let target = available / moves_to_go + increment * 3 / 4;
    // Jamais plus des trois quarts de ce qui reste : il faudra encore jouer.
    let hard = (target * 3).min(available * 3 / 4);
    let soft = (target / 2).min(hard);
    TimeBudget {
        soft,
        hard,
        adaptive: true,
    }
}

/// Budget d'un coup à temps fixe (`go movetime`) : tout le temps accordé,
/// moins la marge `overhead`.
pub fn movetime_budget(movetime: Duration, overhead: Duration) -> TimeBudget {
    let time = movetime.saturating_sub(overhead);
    TimeBudget {
        soft: time,
        hard: time,
        adaptive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn sudden_death_spreads_the_time() {
        // 60 s sans incrément : un trentième du temps visé.
        let budget = clock_budget(ms(60_000), ms(0), None, ms(30));
        assert_eq!(budget.soft, ms(59_970) / 30 / 2);
        assert_eq!(budget.hard, ms(59_970) / 30 * 3);
    }

    #[test]
    fn increment_is_mostly_used() {
        let without = clock_budget(ms(10_000), ms(0), None, ms(0));
        let with = clock_budget(ms(10_000), ms(1_000), None, ms(0));
        assert_eq!(with.hard - without.hard, ms(750) * 3);
    }

    #[test]
    fn never_uses_more_than_three_quarters_of_the_clock() {
        // Dernier coup avant le contrôle, ou énorme incrément : la borne ferme
        // reste aux trois quarts du temps disponible.
        for budget in [
            clock_budget(ms(1_000), ms(0), Some(1), ms(0)),
            clock_budget(ms(100), ms(5_000), None, ms(0)),
        ] {
            assert!(budget.soft <= budget.hard);
            assert!(budget.hard <= ms(750), "{budget:?}");
        }
    }

    #[test]
    fn overhead_and_tiny_clocks() {
        // Moins de temps que la marge : budget nul (seule la profondeur 1,
        // toujours terminée, sera jouée).
        let budget = clock_budget(ms(20), ms(0), None, ms(30));
        assert_eq!(budget.hard, Duration::ZERO);
        assert_eq!(movetime_budget(ms(1_000), ms(30)).hard, ms(970));
        assert_eq!(movetime_budget(ms(10), ms(30)).soft, Duration::ZERO);
    }

    #[test]
    fn combining_budgets_keeps_the_tighter_bounds() {
        let clock = clock_budget(ms(60_000), ms(0), None, ms(0));
        let fixed = movetime_budget(ms(1_500), ms(0));
        assert_eq!(
            clock.min(fixed),
            TimeBudget {
                soft: clock.soft,
                hard: ms(1_500),
                adaptive: false,
            }
        );
        assert!(clock.adaptive && clock.min(clock).adaptive);
    }

    #[test]
    fn the_soft_bound_follows_the_search() {
        // Un meilleur coup stable abrège, un coup qui change prolonge.
        assert!(soft_scale(0, 0) > soft_scale(1, 0));
        assert!(soft_scale(3, 0) < 1.0);
        assert_eq!(soft_scale(4, 0), soft_scale(10, 0));
        // Un score qui baisse prolonge, dans une certaine mesure.
        assert!(soft_scale(2, 50) > soft_scale(2, 0));
        assert_eq!(soft_scale(2, 100), soft_scale(2, 1_000));
        assert!(soft_scale(2, -1_000) >= soft_scale(2, 0) * 0.8);
        // Au plus le triple de la borne de base (moitié du temps visé), donc
        // toujours sous la borne ferme (triple du temps visé).
        assert!(soft_scale(0, 1_000) <= 3.0);
    }
}
