//! Cache des pages lues dans les fichiers de tables.
//!
//! Hors de leur en-tête, décodé à l'ouverture, les fichiers ne sont jamais
//! gardés en mémoire : chaque consultation lit ce qu'il lui faut (une entrée
//! de l'index clairsemé, quelques longueurs de blocs, un bloc compressé) par
//! pages de [`PAGE_SIZE`] octets, et les pages lues restent dans un cache de
//! taille fixe. Quand il est plein, une nouvelle page remplace une page qui
//! n'a pas servi depuis le dernier tour de l'aiguille (algorithme de
//! l'horloge, une approximation de « la moins récemment utilisée »).
//!
//! Les fils de recherche consultent les tables en même temps : le cache est
//! découpé en [`SHARDS`] parties, chacune derrière son verrou, et une page
//! va toujours dans la même partie.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::sync::Mutex;

/// Taille d'une page, en octets.
pub(super) const PAGE_SIZE: usize = 4096;

/// Taille par défaut du cache : 16 Mo.
pub(super) const DEFAULT_CAPACITY: usize = 16 << 20;

/// Nombre de parties du cache, chacune avec son verrou.
const SHARDS: usize = 16;

/// Une page : numéro du fichier et rang de la page dans le fichier.
type PageKey = (u32, u64);

/// Une page en mémoire.
struct Slot {
    key: PageKey,
    data: Box<[u8]>,
    /// Octets valides (moins que la page à la fin du fichier).
    len: usize,
    /// A servi depuis le dernier passage de l'aiguille.
    referenced: bool,
}

/// Une partie du cache.
struct Shard {
    slots: Vec<Slot>,
    index: HashMap<PageKey, usize>,
    /// Prochaine page examinée pour être remplacée.
    hand: usize,
    capacity: usize,
}

/// Un fichier dont on lit les pages : son numéro (unique dans le cache), le
/// fichier ouvert et sa taille.
pub(super) struct Source<'a> {
    pub id: u32,
    pub file: &'a File,
    pub len: u64,
}

/// Le cache des pages, partagé par tous les fichiers d'un jeu de tables.
pub(super) struct PageCache {
    shards: Vec<Mutex<Shard>>,
}

impl PageCache {
    /// Cache d'au plus `capacity` octets (au moins une page par partie).
    pub(super) fn new(capacity: usize) -> PageCache {
        let pages_per_shard = (capacity / PAGE_SIZE / SHARDS).max(1);
        PageCache {
            shards: (0..SHARDS)
                .map(|_| {
                    Mutex::new(Shard {
                        slots: Vec::new(),
                        index: HashMap::new(),
                        hand: 0,
                        capacity: pages_per_shard,
                    })
                })
                .collect(),
        }
    }

    /// Lit `buf.len()` octets de `source` à partir de `offset`, à travers le
    /// cache. Erreur si la lecture sort du fichier ou échoue.
    pub(super) fn read(&self, source: &Source, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .filter(|&end| end <= source.len)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        let mut at = offset;
        let mut out = 0;
        while at < end {
            let page = at / PAGE_SIZE as u64;
            let start = (at % PAGE_SIZE as u64) as usize;
            let n = (PAGE_SIZE - start).min((end - at) as usize);
            self.copy_from_page(source, page, start, &mut buf[out..out + n])?;
            at += n as u64;
            out += n;
        }
        Ok(())
    }

    /// Copie dans `buf` les octets de la page `page` à partir de `start`,
    /// après l'avoir lue dans le fichier si elle n'est pas en mémoire.
    fn copy_from_page(
        &self,
        source: &Source,
        page: u64,
        start: usize,
        buf: &mut [u8],
    ) -> io::Result<()> {
        let key = (source.id, page);
        // Les pages voisines d'un même fichier vont dans des parties
        // différentes : une recherche qui parcourt un bloc ne bloque pas
        // les autres fils sur un seul verrou.
        let shard = (source.id as usize)
            .wrapping_mul(31)
            .wrapping_add(page as usize)
            % SHARDS;
        let mut shard = self.shards[shard].lock().unwrap_or_else(|e| e.into_inner());
        let slot = match shard.index.get(&key) {
            Some(&slot) => slot,
            None => shard.load(source, key)?,
        };
        let slot = &mut shard.slots[slot];
        slot.referenced = true;
        let bytes = slot
            .data
            .get(start..start + buf.len())
            .filter(|_| start + buf.len() <= slot.len)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        buf.copy_from_slice(bytes);
        Ok(())
    }

    /// Nombre de pages en mémoire.
    #[cfg(test)]
    pub(super) fn pages(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| shard.lock().unwrap().slots.len())
            .sum()
    }

    /// Nombre maximal de pages en mémoire.
    #[cfg(test)]
    pub(super) fn capacity_pages(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| shard.lock().unwrap().capacity)
            .sum()
    }
}

impl Shard {
    /// Lit la page `key` dans le fichier et la range, à une place libre ou à
    /// celle d'une page qui n'a pas servi récemment ; renvoie sa place.
    fn load(&mut self, source: &Source, key: PageKey) -> io::Result<usize> {
        let offset = key.1 * PAGE_SIZE as u64;
        let len = (source.len - offset).min(PAGE_SIZE as u64) as usize;
        let slot = if self.slots.len() < self.capacity {
            self.slots.push(Slot {
                key,
                data: vec![0; PAGE_SIZE].into_boxed_slice(),
                len: 0,
                referenced: false,
            });
            self.slots.len() - 1
        } else {
            loop {
                let hand = self.hand;
                self.hand = (self.hand + 1) % self.slots.len();
                if self.slots[hand].referenced {
                    self.slots[hand].referenced = false;
                } else {
                    let old = self.slots[hand].key;
                    self.index.remove(&old);
                    break hand;
                }
            }
        };
        let read = read_at(source.file, &mut self.slots[slot].data[..len], offset);
        if let Err(err) = read {
            // La place reste libre : sa clé ne mène plus à rien.
            self.slots[slot].len = 0;
            self.slots[slot].key = (u32::MAX, u64::MAX);
            return Err(err);
        }
        self.slots[slot].key = key;
        self.slots[slot].len = len;
        self.index.insert(key, slot);
        Ok(slot)
    }
}

/// Lit `buf.len()` octets du fichier à partir de `offset`.
#[cfg(unix)]
pub(super) fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.read_exact_at(buf, offset)
}

/// Lit `buf.len()` octets du fichier à partir de `offset`.
#[cfg(windows)]
pub(super) fn read_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Lit `buf.len()` octets du fichier à partir de `offset`.
#[cfg(not(any(unix, windows)))]
pub(super) fn read_at(_file: &File, _buf: &mut [u8], _offset: u64) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use std::io::Write;
    use std::path::PathBuf;

    /// Un fichier temporaire de `len` octets pseudo-aléatoires, effacé à la
    /// fin du test.
    struct TempFile {
        path: PathBuf,
        bytes: Vec<u8>,
    }

    impl TempFile {
        fn new(name: &str, len: usize) -> TempFile {
            let mut rng = Rng::new(len as u64 + 7);
            let bytes: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
            let path = std::env::temp_dir().join(format!(
                "prime-cache-test-{}-{name}.bin",
                std::process::id()
            ));
            File::create(&path).unwrap().write_all(&bytes).unwrap();
            TempFile { path, bytes }
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// Lectures au hasard, à cheval sur plusieurs pages et jusqu'à la
    /// dernière (incomplète) : toujours les octets du fichier, et jamais plus
    /// de pages en mémoire que la capacité.
    #[test]
    fn reads_match_the_file_and_respect_the_capacity() {
        let temp = TempFile::new("ranges", 5 * PAGE_SIZE + 123);
        let file = File::open(&temp.path).unwrap();
        let source = Source {
            id: 3,
            file: &file,
            len: temp.bytes.len() as u64,
        };
        // Une page par partie : le cache doit sans cesse remplacer des pages.
        for capacity in [0, 2 * SHARDS * PAGE_SIZE, DEFAULT_CAPACITY] {
            let cache = PageCache::new(capacity);
            let mut rng = Rng::new(capacity as u64);
            for _ in 0..2000 {
                let len = rng.below(3 * PAGE_SIZE);
                let offset = rng.below(temp.bytes.len() - len + 1);
                let mut buf = vec![0; len];
                cache.read(&source, offset as u64, &mut buf).unwrap();
                assert_eq!(buf, temp.bytes[offset..offset + len]);
                assert!(cache.pages() <= cache.capacity_pages());
            }
        }
        // Lire au-delà de la fin est une erreur.
        let cache = PageCache::new(DEFAULT_CAPACITY);
        let mut buf = [0; 10];
        assert!(cache.read(&source, source.len - 5, &mut buf).is_err());
        assert!(cache.read(&source, u64::MAX - 2, &mut buf).is_err());
    }

    /// Plusieurs fils lisent deux fichiers en même temps, dans un cache trop
    /// petit pour les contenir : chacun lit toujours les bons octets.
    #[test]
    fn concurrent_reads() {
        let a = TempFile::new("a", 40 * PAGE_SIZE);
        let b = TempFile::new("b", 25 * PAGE_SIZE + 17);
        let files = [File::open(&a.path).unwrap(), File::open(&b.path).unwrap()];
        let cache = PageCache::new(SHARDS * PAGE_SIZE);
        std::thread::scope(|scope| {
            for t in 0..4u64 {
                let (cache, files, a, b) = (&cache, &files, &a, &b);
                scope.spawn(move || {
                    let mut rng = Rng::new(100 + t);
                    for _ in 0..3000 {
                        let which = rng.below(2);
                        let bytes = if which == 0 { &a.bytes } else { &b.bytes };
                        let source = Source {
                            id: which as u32,
                            file: &files[which],
                            len: bytes.len() as u64,
                        };
                        let len = 1 + rng.below(100);
                        let offset = rng.below(bytes.len() - len);
                        let mut buf = vec![0; len];
                        cache.read(&source, offset as u64, &mut buf).unwrap();
                        assert_eq!(buf, bytes[offset..offset + len]);
                    }
                });
            }
        });
    }
}
