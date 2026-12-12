//! Paramètres réglables de la recherche : marges des élagages, formule de
//! réduction des coups tardifs, fenêtre d'aspiration, bonus d'historique,
//! marges des extensions singulières.
//!
//! Dans l'exécutable ordinaire, chacun est une constante, et le compilateur
//! le traite comme tel. Compilé avec `--features tune`, Prime offre chacun
//! comme option UCI (`setoption name RfpMargin value 80`), et `prime spsa`
//! les décrit au format d'OpenBench, celui du réglage automatique par
//! `tournament/spsa.mjs`.

#[cfg(feature = "tune")]
use std::sync::atomic::{AtomicI32, Ordering};

/// Déclare les paramètres : nom de la fonction qui donne la valeur, nom de
/// l'option UCI, valeur par défaut, bornes, et décalage de fin de réglage
/// pour SPSA (de l'ordre du vingtième de l'intervalle).
macro_rules! params {
    ($(
        $(#[doc = $doc:literal])*
        $name:ident, $option:literal, $default:literal, $min:literal..=$max:literal, $c_end:literal;
    )*) => {
        $(
            $(#[doc = $doc])*
            #[cfg(not(feature = "tune"))]
            #[inline(always)]
            pub const fn $name() -> i32 {
                $default
            }

            $(#[doc = $doc])*
            #[cfg(feature = "tune")]
            #[inline]
            pub fn $name() -> i32 {
                values::$name.load(Ordering::Relaxed)
            }
        )*

        /// Valeurs courantes des paramètres.
        #[cfg(feature = "tune")]
        #[allow(non_upper_case_globals)]
        mod values {
            use std::sync::atomic::AtomicI32;
            $(pub static $name: AtomicI32 = AtomicI32::new($default);)*
        }

        /// Les paramètres, dans l'ordre de leur déclaration.
        #[cfg(feature = "tune")]
        pub static PARAMS: &[Param] = &[
            $(Param {
                name: $option,
                default: $default,
                min: $min,
                max: $max,
                c_end: $c_end,
                value: &values::$name,
            },)*
        ];
    };
}

params! {
    /// Élagage des positions trop belles : marge par demi-coup restant.
    rfp_margin, "RfpMargin", 75, 20..=200, 8;
    /// Élagage des coups tranquilles sans espoir : marge de base.
    futility_base, "FutilityBase", 90, 0..=250, 10;
    /// Élagage des coups tranquilles sans espoir : marge par demi-coup
    /// restant.
    futility_margin, "FutilityMargin", 60, 20..=200, 8;
    /// Élagage des coups tranquilles qui perdent du matériel : perte tolérée
    /// par demi-coup restant.
    see_quiet_margin, "SeeQuietMargin", 64, 10..=200, 8;
    /// Élagage des prises qui perdent du matériel : perte tolérée par carré
    /// de la profondeur restante.
    see_tactical_margin, "SeeTacticalMargin", 20, 5..=80, 3;
    /// Élagage des prises dans la quiescence : marge au-delà du gain de la
    /// prise.
    delta_margin, "DeltaMargin", 200, 50..=500, 15;
    /// Fenêtre d'aspiration initiale, de part et d'autre du score précédent.
    aspiration_window, "AspirationWindow", 20, 5..=80, 3;
    /// Réduction des coups tardifs : terme constant, en centièmes de
    /// demi-coup.
    lmr_base, "LmrBase", 75, 0..=200, 8;
    /// Réduction des coups tardifs : diviseur du produit des logarithmes, en
    /// centièmes.
    lmr_divisor, "LmrDivisor", 225, 120..=400, 12;
    /// Note d'historique qui vaut un demi-coup de réduction en plus ou en
    /// moins.
    lmr_history_step, "LmrHistoryStep", 8192, 2048..=32768, 800;
    /// Bonus d'historique d'une coupure : facteur du carré de la profondeur.
    history_bonus_scale, "HistoryBonusScale", 16, 4..=64, 2;
    /// Bonus d'historique d'une coupure : plafond.
    history_bonus_max, "HistoryBonusMax", 1024, 256..=4096, 100;
    /// Extension singulière : marge sous le score de la table, en seizièmes
    /// de centipion par demi-coup de profondeur, que les autres coups doivent
    /// atteindre pour que le coup de la table ne soit pas singulier.
    singular_margin, "SingularMargin", 32, 8..=96, 4;
    /// Extension double : marge supplémentaire sous laquelle les autres coups
    /// doivent rester pour que le coup de la table soit cherché deux
    /// demi-coups plus loin.
    double_extension_margin, "DoubleExtensionMargin", 15, 0..=60, 3;
}

/// Un paramètre réglable : son option UCI, ses bornes, sa valeur courante.
#[cfg(feature = "tune")]
pub struct Param {
    pub name: &'static str,
    pub default: i32,
    pub min: i32,
    pub max: i32,
    /// Décalage de fin de réglage pour SPSA.
    pub c_end: i32,
    value: &'static AtomicI32,
}

#[cfg(feature = "tune")]
impl Param {
    pub fn get(&self) -> i32 {
        self.value.load(Ordering::Relaxed)
    }

    /// Change la valeur, ramenée entre les bornes.
    pub fn set(&self, value: i32) {
        self.value
            .store(value.clamp(self.min, self.max), Ordering::Relaxed);
    }

    /// Ligne de l'option UCI.
    pub fn uci_option(&self) -> String {
        format!(
            "option name {} type spin default {} min {} max {}",
            self.name, self.default, self.min, self.max
        )
    }

    /// Ligne au format d'OpenBench : nom, int, valeur, min, max, c_end,
    /// r_end.
    pub fn spsa_line(&self) -> String {
        format!(
            "{}, int, {}, {}, {}, {}, 0.002",
            self.name,
            self.get(),
            self.min,
            self.max,
            self.c_end
        )
    }
}

/// Le paramètre dont l'option UCI s'appelle `name` (casse indifférente).
#[cfg(feature = "tune")]
pub fn find(name: &str) -> Option<&'static Param> {
    PARAMS
        .iter()
        .find(|param| param.name.eq_ignore_ascii_case(name))
}

#[cfg(all(test, feature = "tune"))]
mod tests {
    use super::*;

    #[test]
    fn parameters_are_options_within_their_bounds() {
        let param = find("rfpmargin").expect("RfpMargin");
        assert_eq!(param.get(), rfp_margin());
        param.set(10_000);
        assert_eq!(rfp_margin(), param.max);
        param.set(param.default);
        for param in PARAMS {
            assert!(
                (param.min..=param.max).contains(&param.default),
                "{}",
                param.name
            );
            assert!(param.c_end > 0, "{}", param.name);
        }
    }
}
