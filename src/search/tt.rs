//! Table de transposition.
//!
//! Une même position est souvent atteinte par plusieurs ordres de coups
//! (« transpositions »), et chaque itération de l'approfondissement revisite
//! les positions de la précédente. La table garde, pour chaque position
//! cherchée, le résultat de sa recherche : meilleur coup, score, profondeur et
//! nature du score. Une position déjà connue peut ainsi être coupée sans
//! recherche, ou au moins essayer en premier le coup qui avait été le
//! meilleur.
//!
//! La table est un tableau d'entrées de 16 octets, indexé par le hash Zobrist
//! de la position. Chaque entrée garde le hash complet, pour vérifier qu'elle
//! décrit bien la position demandée.
//!
//! # Partage entre fils, sans verrou
//!
//! Tous les fils de la recherche lisent et écrivent la même table, sans
//! verrou : une entrée est faite de deux mots de 64 bits atomiques, les
//! données (coup, score, profondeur, nature et génération) et le hash combiné
//! aux données par un « ou exclusif » (technique de Hyatt). Deux fils qui
//! écrivent en même temps la même entrée peuvent y laisser le hash de l'un et
//! les données de l'autre ; le hash reconstitué (`mot ^ données`) ne correspond
//! alors à aucune des deux positions, et l'entrée est ignorée. Une lecture ne
//! rend donc jamais des données mêlées. Les accès atomiques « relâchés » ne
//! coûtent pas plus cher, sur x86-64, que des accès ordinaires.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::eval::Value;
use crate::moves::Move;
use crate::search::TB_WIN_BOUND;

/// Taille par défaut de la table, en mégaoctets (option UCI `Hash`).
pub const DEFAULT_HASH_MB: usize = 16;

/// Taille maximale de la table, en mégaoctets.
pub const MAX_HASH_MB: usize = 4096;

/// Nature du score enregistré.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Score exact.
    Exact,
    /// Borne inférieure : la recherche a été coupée (coupure bêta), le vrai
    /// score est au moins celui-ci.
    Lower,
    /// Borne supérieure : aucun coup n'a dépassé alpha, le vrai score est au
    /// plus celui-ci.
    Upper,
}

/// Données d'une entrée, tassées dans un mot de 64 bits (dont 48 utilisés).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Data {
    mv: u16,
    score: i16,
    depth: u8,
    /// Nature du score (2 bits de poids faible, 0 pour une entrée vide) et
    /// génération (6 bits de poids fort).
    flags: u8,
}

impl Data {
    fn pack(self) -> u64 {
        u64::from(self.mv)
            | u64::from(self.score as u16) << 16
            | u64::from(self.depth) << 32
            | u64::from(self.flags) << 40
    }

    fn unpack(bits: u64) -> Data {
        Data {
            mv: bits as u16,
            score: (bits >> 16) as u16 as i16,
            depth: (bits >> 32) as u8,
            flags: (bits >> 40) as u8,
        }
    }

    fn bound(self) -> Option<Bound> {
        match self.flags & 3 {
            1 => Some(Bound::Exact),
            2 => Some(Bound::Lower),
            3 => Some(Bound::Upper),
            _ => None,
        }
    }

    fn generation(self) -> u8 {
        self.flags >> 2
    }
}

/// Une entrée de la table, sur 16 octets : le hash de la position combiné aux
/// données par un « ou exclusif », et les données. Une entrée vide vaut zéro.
#[derive(Debug, Default)]
struct Entry {
    key_xor_data: AtomicU64,
    data: AtomicU64,
}

impl Entry {
    /// Le hash et les données de l'entrée. Si l'entrée est en cours d'écriture
    /// par un autre fil, le hash rendu ne correspond à aucune position réelle.
    #[inline]
    fn load(&self) -> (u64, Data) {
        let data = self.data.load(Ordering::Relaxed);
        let key = self.key_xor_data.load(Ordering::Relaxed) ^ data;
        (key, Data::unpack(data))
    }

    #[inline]
    fn save(&self, key: u64, data: Data) {
        let data = data.pack();
        self.key_xor_data.store(key ^ data, Ordering::Relaxed);
        self.data.store(data, Ordering::Relaxed);
    }
}

/// Ce que la table sait d'une position.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TtHit {
    /// Meilleur coup trouvé (aucun si tous les coups étaient sous alpha).
    pub mv: Option<Move>,
    /// Score, ramené à la distance de la racine courante pour les mats.
    pub score: Value,
    /// Profondeur de la recherche qui a produit ce score.
    pub depth: u32,
    pub bound: Bound,
}

/// Les scores de mat (et de gain selon les tables de finales) sont comptés
/// depuis la racine (`MATE - n`). Dans la table, ils sont comptés depuis la
/// position elle-même, pour rester justes quand elle est retrouvée à une
/// autre distance de la racine.
fn score_to_tt(score: Value, ply: usize) -> i16 {
    let score = if score >= TB_WIN_BOUND {
        score + ply as Value
    } else if score <= -TB_WIN_BOUND {
        score - ply as Value
    } else {
        score
    };
    score as i16
}

fn score_from_tt(score: i16, ply: usize) -> Value {
    let score = Value::from(score);
    if score >= TB_WIN_BOUND {
        score - ply as Value
    } else if score <= -TB_WIN_BOUND {
        score + ply as Value
    } else {
        score
    }
}

/// La table de transposition. Pendant une recherche, tous les fils la
/// partagent par une référence commune : [`probe`](Self::probe),
/// [`store`](Self::store) et [`hashfull`](Self::hashfull) ne demandent pas
/// d'accès exclusif. Entre deux recherches, les autres méthodes la
/// redimensionnent, la vident ou changent de génération.
pub struct TranspositionTable {
    entries: Vec<Entry>,
    /// Génération courante, incrémentée à chaque recherche : les entrées des
    /// recherches précédentes sont remplacées en priorité.
    generation: u8,
}

impl TranspositionTable {
    /// Table de `mb` mégaoctets ; 0 donne une table désactivée (toujours
    /// vide), utile aux tests.
    pub fn new(mb: usize) -> TranspositionTable {
        let mut table = TranspositionTable {
            entries: Vec::new(),
            generation: 0,
        };
        table
            .resize(mb)
            .expect("allocation de la table de transposition");
        table
    }

    /// Change la taille de la table, qui est vidée. En cas d'échec de
    /// l'allocation, la table garde sa taille et son contenu.
    pub fn resize(&mut self, mb: usize) -> Result<(), String> {
        let len = mb.min(MAX_HASH_MB) * 1024 * 1024 / std::mem::size_of::<Entry>();
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(len)
            .map_err(|_| format!("cannot allocate {mb} MB for the hash table"))?;
        entries.resize_with(len, Entry::default);
        self.entries = entries;
        self.generation = 0;
        Ok(())
    }

    /// Vide la table (nouvelle partie).
    pub fn clear(&mut self) {
        for entry in &mut self.entries {
            *entry = Entry::default();
        }
        self.generation = 0;
    }

    /// Nombre d'entrées.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vrai si la table est désactivée (aucune entrée).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Signale le début d'une nouvelle recherche.
    pub fn new_search(&mut self) {
        self.generation = (self.generation + 1) & 63;
    }

    /// Indice de l'entrée d'un hash : les bits de poids fort du produit
    /// `key × len` répartissent les hash sur toute la table, quelle que soit
    /// sa taille (pas besoin d'une puissance de deux).
    #[inline]
    fn index(&self, key: u64) -> usize {
        ((u128::from(key) * self.entries.len() as u128) >> 64) as usize
    }

    /// Ce que la table sait de la position de hash `key`, atteinte à `ply`
    /// demi-coups de la racine.
    #[inline]
    pub fn probe(&self, key: u64, ply: usize) -> Option<TtHit> {
        if self.entries.is_empty() {
            return None;
        }
        let (entry_key, data) = self.entries[self.index(key)].load();
        let bound = data.bound()?;
        if entry_key != key {
            return None;
        }
        Some(TtHit {
            mv: (data.mv != 0).then(|| Move::from_u16(data.mv)),
            score: score_from_tt(data.score, ply),
            depth: u32::from(data.depth),
            bound,
        })
    }

    /// Enregistre le résultat de la recherche de la position `key`, atteinte
    /// à `ply` demi-coups de la racine.
    ///
    /// Une entrée ne cède sa place qu'à la même position, à une recherche au
    /// moins aussi profonde, ou si elle date d'une recherche précédente. Quand
    /// le nouveau résultat n'a pas de meilleur coup, celui déjà connu pour la
    /// même position est conservé.
    #[inline]
    pub fn store(
        &self,
        key: u64,
        mv: Option<Move>,
        score: Value,
        depth: u32,
        bound: Bound,
        ply: usize,
    ) {
        if self.entries.is_empty() {
            return;
        }
        let generation = self.generation;
        let entry = &self.entries[self.index(key)];
        let (entry_key, old) = entry.load();
        let same_position = entry_key == key && old.bound().is_some();
        let replace = same_position
            || old.bound().is_none()
            || old.generation() != generation
            || depth >= u32::from(old.depth);
        if !replace {
            return;
        }
        let mv = match mv {
            Some(mv) => mv.to_u16(),
            None if same_position => old.mv,
            None => 0,
        };
        let bound_bits = match bound {
            Bound::Exact => 1,
            Bound::Lower => 2,
            Bound::Upper => 3,
        };
        entry.save(
            key,
            Data {
                mv,
                score: score_to_tt(score, ply),
                depth: depth.min(u32::from(u8::MAX)) as u8,
                flags: (generation << 2) | bound_bits,
            },
        );
    }

    /// Remplissage en pour mille, estimé sur les 1000 premières entrées : part
    /// des entrées écrites pendant la recherche en cours (`info hashfull`).
    pub fn hashfull(&self) -> u32 {
        let sample = &self.entries[..self.entries.len().min(1000)];
        if sample.is_empty() {
            return 0;
        }
        let used = sample
            .iter()
            .map(|entry| entry.load().1)
            .filter(|data| data.bound().is_some() && data.generation() == self.generation)
            .count();
        (used * 1000 / sample.len()) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{mate_in, mated_in};
    use crate::types::Square;

    fn some_move() -> Move {
        Move::new(Square::E2, Square::E4, Move::DOUBLE_PUSH)
    }

    #[test]
    fn entries_take_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<Entry>(), 16);
        assert_eq!(TranspositionTable::new(1).len(), 65_536);
        assert!(TranspositionTable::new(0).is_empty());
    }

    #[test]
    fn data_survive_packing() {
        for data in [
            Data::default(),
            Data {
                mv: some_move().to_u16(),
                score: -31_000,
                depth: 255,
                flags: 0xff,
            },
            Data {
                mv: u16::MAX,
                score: i16::MAX,
                depth: 7,
                flags: (63 << 2) | 1,
            },
        ] {
            assert_eq!(Data::unpack(data.pack()), data);
            assert_eq!(data.pack() >> 48, 0);
        }
    }

    #[test]
    fn store_then_probe() {
        let tt = TranspositionTable::new(1);
        let key = 0x1234_5678_9abc_def0;
        assert_eq!(tt.probe(key, 0), None);
        tt.store(key, Some(some_move()), -42, 5, Bound::Lower, 3);
        let hit = tt.probe(key, 7).unwrap();
        assert_eq!(hit.mv, Some(some_move()));
        assert_eq!((hit.score, hit.depth, hit.bound), (-42, 5, Bound::Lower));
        // Un autre hash tombant sur la même entrée n'est pas confondu.
        let other = key ^ 1;
        assert_eq!(tt.index(other), tt.index(key));
        assert_eq!(tt.probe(other, 0), None);
    }

    #[test]
    fn a_torn_entry_is_ignored() {
        let tt = TranspositionTable::new(1);
        let (key, other) = (0x0123_4567_89ab_cdef, 0x0123_4567_89ab_cdee);
        assert_eq!(tt.index(other), tt.index(key));
        tt.store(key, Some(some_move()), 10, 4, Bound::Exact, 0);
        // Un autre fil écrit la même entrée pour une autre position, mais
        // seules ses données ont remplacé les nôtres (écritures croisées).
        let entry = &tt.entries[tt.index(key)];
        let theirs = Data {
            mv: 0,
            score: -500,
            depth: 9,
            flags: 2,
        };
        entry.data.store(theirs.pack(), Ordering::Relaxed);
        assert_eq!(tt.probe(key, 0), None);
        assert_eq!(tt.probe(other, 0), None);
        // L'écriture complète de l'autre fil rend l'entrée de nouveau lisible.
        entry.save(other, theirs);
        assert_eq!(tt.probe(other, 0).unwrap().score, -500);
        assert_eq!(tt.probe(key, 0), None);
    }

    #[test]
    fn threads_share_the_table_without_mixing_entries() {
        // Huit fils écrivent et relisent sans cesse des positions qui se
        // disputent les mêmes 64 entrées. Chaque position a ses propres
        // données (déduites de son hash) : une lecture qui mêlerait deux
        // écritures serait repérée.
        let mut tt = TranspositionTable::new(1);
        tt.entries.truncate(64);
        let data_of = |key: u64| ((key % 2000) as Value - 1000, 1 + (key % 60) as u32);
        let hits = std::sync::atomic::AtomicU64::new(0);
        std::thread::scope(|scope| {
            for thread in 0..8u64 {
                let (tt, hits) = (&tt, &hits);
                scope.spawn(move || {
                    let mut key = thread + 1;
                    for _ in 0..200_000 {
                        key = key.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(thread);
                        let (score, depth) = data_of(key);
                        tt.store(key, None, score, depth, Bound::Exact, 0);
                        let probe = key.wrapping_mul(0xD1B5_4A32_D192_ED03);
                        if let Some(hit) = tt.probe(probe, 0) {
                            assert_eq!((hit.score, hit.depth), data_of(probe));
                            hits.fetch_add(1, Ordering::Relaxed);
                        }
                        if let Some(hit) = tt.probe(key, 0) {
                            assert_eq!((hit.score, hit.depth), data_of(key));
                            hits.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert!(hits.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn mate_scores_follow_the_distance_to_the_root() {
        let tt = TranspositionTable::new(1);
        // Mat en 5 demi-coups depuis la racine, vu à 2 demi-coups de la racine
        // (donc mat en 3 depuis cette position).
        tt.store(1, None, mate_in(5), 4, Bound::Exact, 2);
        // Retrouvée à 6 demi-coups d'une autre racine : mat en 9 depuis elle.
        assert_eq!(tt.probe(1, 6).unwrap().score, mate_in(9));
        tt.store(2, None, mated_in(4), 4, Bound::Exact, 1);
        assert_eq!(tt.probe(2, 0).unwrap().score, mated_in(3));
    }

    #[test]
    fn replacement_policy() {
        let mut tt = TranspositionTable::new(1);
        let key = 0xdead_beef_0000_0001;
        let rival = key ^ 2; // même entrée, autre position
        assert_eq!(tt.index(rival), tt.index(key));

        tt.store(key, Some(some_move()), 10, 6, Bound::Exact, 0);
        // Une recherche moins profonde d'une autre position ne remplace pas...
        tt.store(rival, None, 20, 3, Bound::Upper, 0);
        assert_eq!(tt.probe(key, 0).unwrap().depth, 6);
        // ... sauf si l'entrée date d'une recherche précédente.
        tt.new_search();
        tt.store(rival, None, 20, 3, Bound::Upper, 0);
        assert_eq!(tt.probe(key, 0), None);
        assert_eq!(tt.probe(rival, 0).unwrap().score, 20);

        // La même position est toujours mise à jour, en gardant son coup si
        // le nouveau résultat n'en a pas.
        tt.store(rival, Some(some_move()), 30, 5, Bound::Lower, 0);
        tt.store(rival, None, 25, 2, Bound::Upper, 0);
        let hit = tt.probe(rival, 0).unwrap();
        assert_eq!((hit.score, hit.depth, hit.mv), (25, 2, Some(some_move())));
    }

    #[test]
    fn clear_resize_and_hashfull() {
        let mut tt = TranspositionTable::new(1);
        assert_eq!(tt.hashfull(), 0);
        for key in 0..20_000u64 {
            tt.store(
                key.wrapping_mul(0x9E37_79B9_7F4A_7C15),
                None,
                0,
                1,
                Bound::Exact,
                0,
            );
        }
        assert!(tt.hashfull() > 100, "{}", tt.hashfull());
        tt.clear();
        assert_eq!(tt.hashfull(), 0);
        tt.resize(2).unwrap();
        assert_eq!(tt.len(), 131_072);
        // Une table désactivée n'enregistre rien.
        let disabled = TranspositionTable::new(0);
        disabled.store(1, None, 0, 1, Bound::Exact, 0);
        assert_eq!(disabled.probe(1, 0), None);
        assert_eq!(disabled.hashfull(), 0);
    }
}
