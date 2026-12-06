//! Horloge de la recherche.
//!
//! Partout, c'est celle de la bibliothèque standard
//! ([`std::time::Instant`]). Dans le navigateur (WebAssembly sans système
//! d'exploitation), la bibliothèque standard n'a pas d'horloge : le temps
//! vient de la page, qui fournit la fonction `prime_now` (en millisecondes,
//! `performance.now()`).

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(target_arch = "wasm32")]
pub use web::Instant;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::ops::Add;
    use std::time::Duration;

    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Millisecondes écoulées depuis un instant fixe.
        fn prime_now() -> f64;
    }

    /// Instant mesuré par la page, en millisecondes.
    #[derive(Copy, Clone, Debug, PartialEq, PartialOrd)]
    pub struct Instant(f64);

    impl Instant {
        /// Maintenant.
        pub fn now() -> Instant {
            // SAFETY: fonction de la page, sans argument ni effet de bord.
            Instant(unsafe { prime_now() })
        }

        /// Temps écoulé depuis cet instant.
        pub fn elapsed(&self) -> Duration {
            Duration::from_secs_f64(((Instant::now().0 - self.0) / 1000.0).max(0.0))
        }
    }

    impl Add<Duration> for Instant {
        type Output = Instant;

        fn add(self, duration: Duration) -> Instant {
            Instant(self.0 + duration.as_secs_f64() * 1000.0)
        }
    }
}
