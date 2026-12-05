//! Générateur pseudo-aléatoire du moteur.
//!
//! xorshift64, initialisé par splitmix64 pour que deux graines voisines
//! donnent des suites sans rapport. Rapide, reproductible (la même graine
//! donne toujours la même suite) et sans dépendance ; il n'a aucune prétention
//! cryptographique. Il sert au tirage des ouvertures, à la génération des
//! données d'entraînement et à l'entraînement du réseau.

/// Générateur xorshift64.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// Générateur de graine `seed`.
    pub fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // L'état de xorshift ne doit jamais être nul.
        Rng(z | 1)
    }

    /// Entier suivant, sur 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Entier tiré dans `0..n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// Réel tiré uniformément dans `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        // Les 24 bits de poids fort : autant que la mantisse d'un f32.
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Mélange `items` (Fisher-Yates) : toutes les permutations sont
    /// également probables.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_numbers_cover_their_range() {
        let mut rng = Rng::new(0);
        let mut counts = [0u32; 5];
        for _ in 0..5000 {
            counts[rng.below(5)] += 1;
        }
        for count in counts {
            assert!((800..1200).contains(&count), "{counts:?}");
        }
        // Graines voisines : suites différentes dès le premier tirage.
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn reals_are_uniform_in_the_unit_interval() {
        let mut rng = Rng::new(5);
        let mut sum = 0.0;
        for _ in 0..10_000 {
            let x = rng.unit();
            assert!((0.0..1.0).contains(&x));
            sum += x;
        }
        assert!((sum / 10_000.0 - 0.5).abs() < 0.02, "{sum}");
    }

    #[test]
    fn shuffling_permutes_the_items() {
        let mut items: Vec<u32> = (0..100).collect();
        Rng::new(9).shuffle(&mut items);
        assert_ne!(items, (0..100).collect::<Vec<_>>());
        let mut sorted = items.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..100).collect::<Vec<_>>());
    }
}
