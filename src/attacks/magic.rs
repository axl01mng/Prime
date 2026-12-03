//! Magic bitboards pour les fous et les tours.
//!
//! Les attaques d'une pièce glissante en `sq` ne dépendent que de l'occupation
//! des cases de son « masque » : ses rayons, privés de leur dernière case (une
//! pièce posée au bout d'un rayon ne cache rien au-delà). Pour chaque case, un
//! nombre « magique » transforme cette occupation en index de table :
//! `((occupation & masque) × magique) >> décalage`. Il est choisi pour éviter
//! toute collision gênante : deux occupations ne partagent une entrée que si
//! elles produisent les mêmes attaques. Une attaque se lit alors en une
//! multiplication et un accès mémoire.
//!
//! Les nombres magiques (en fin de fichier) ont été trouvés par une recherche
//! aléatoire à graine fixe. Le test `magic_numbers_come_from_the_generator`
//! refait cette recherche et vérifie qu'elle redonne exactement ces
//! constantes. Au premier usage, il ne reste qu'à remplir les tables (quelques
//! millisecondes), au lieu de chercher les nombres (environ 200 ms).

use std::sync::OnceLock;

use super::{sliding_attacks, BISHOP_DIRECTIONS, ROOK_DIRECTIONS};
use crate::bitboard::{file_bb, rank_bb, Bitboard, FILE_A, FILE_H, RANK_1, RANK_8};
use crate::types::Square;

/// Paramètres magiques d'une case.
#[derive(Copy, Clone, Default)]
struct Magic {
    /// Cases dont l'occupation influe sur les attaques.
    mask: Bitboard,
    magic: u64,
    /// `64 - nombre de cases du masque`.
    shift: u32,
    /// Début de la sous-table de cette case dans `SliderTables::attacks`.
    offset: usize,
}

impl Magic {
    #[inline(always)]
    fn index(&self, occupied: Bitboard) -> usize {
        self.offset + ((occupied & self.mask).wrapping_mul(self.magic) >> self.shift) as usize
    }
}

/// Paramètres des 64 cases pour le fou et la tour, et table d'attaques
/// commune (107 648 entrées, environ 840 Kio).
struct SliderTables {
    bishop: [Magic; 64],
    rook: [Magic; 64],
    attacks: Vec<Bitboard>,
}

static TABLES: OnceLock<SliderTables> = OnceLock::new();

#[inline(always)]
fn tables() -> &'static SliderTables {
    TABLES.get_or_init(SliderTables::build)
}

pub(super) fn init() {
    tables();
}

#[inline(always)]
pub(super) fn bishop_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    let tables = tables();
    tables.attacks[tables.bishop[sq.index()].index(occupied)]
}

#[inline(always)]
pub(super) fn rook_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    let tables = tables();
    tables.attacks[tables.rook[sq.index()].index(occupied)]
}

impl SliderTables {
    fn build() -> SliderTables {
        let mut attacks = Vec::new();
        let bishop = fill_tables(&BISHOP_DIRECTIONS, &BISHOP_MAGICS, &mut attacks);
        let rook = fill_tables(&ROOK_DIRECTIONS, &ROOK_MAGICS, &mut attacks);
        SliderTables {
            bishop,
            rook,
            attacks,
        }
    }
}

/// Masque de la case `sq` : les cases dont l'occupation compte. On retire les
/// rangées et colonnes du bord, sauf celle où se trouve la pièce, dont les
/// cases sont alors des cases intermédiaires de ses rayons.
fn relevant_mask(sq: Square, directions: &[(i8, i8)]) -> Bitboard {
    let edges =
        ((RANK_1 | RANK_8) & !rank_bb(sq.rank())) | ((FILE_A | FILE_H) & !file_bb(sq.file()));
    sliding_attacks(sq, 0, directions) & !edges
}

/// Appelle `f` pour chacun des sous-ensembles de `mask`, l'ensemble vide
/// compris (énumération « carry-rippler »).
fn for_each_subset(mask: Bitboard, mut f: impl FnMut(Bitboard)) {
    let mut subset: Bitboard = 0;
    loop {
        f(subset);
        subset = subset.wrapping_sub(mask) & mask;
        if subset == 0 {
            break;
        }
    }
}

/// Remplit, à la suite de `attacks`, les tables d'une pièce glissante à partir
/// de ses nombres magiques, et renvoie les paramètres des 64 cases.
fn fill_tables(
    directions: &[(i8, i8)],
    magics: &[u64; 64],
    attacks: &mut Vec<Bitboard>,
) -> [Magic; 64] {
    let mut entries = [Magic::default(); 64];
    for sq in Square::all() {
        let mask = relevant_mask(sq, directions);
        let bits = mask.count_ones();
        let entry = Magic {
            mask,
            magic: magics[sq.index()],
            shift: 64 - bits,
            offset: attacks.len(),
        };
        attacks.resize(entry.offset + (1 << bits), 0);
        for_each_subset(mask, |occupied| {
            let attack = sliding_attacks(sq, occupied, directions);
            let slot = &mut attacks[entry.index(occupied)];
            // Une entrée déjà remplie doit contenir les mêmes attaques, sinon le
            // nombre magique ne convient pas. Une attaque n'est jamais vide :
            // 0 signifie donc « entrée libre ».
            assert!(
                *slot == 0 || *slot == attack,
                "nombre magique invalide en {sq}"
            );
            *slot = attack;
        });
        entries[sq.index()] = entry;
    }
    entries
}

// ---------------------------------------------------------------------------
// Nombres magiques (voir `magic_numbers_come_from_the_generator`)
// ---------------------------------------------------------------------------

#[rustfmt::skip]
const BISHOP_MAGICS: [u64; 64] = [
    0x0040100A50810210, 0x031005481B0A4002, 0x0008908102000002, 0x0004040085000842,
    0x8014030800048008, 0x2011C80840001000, 0x5804012842111202, 0x0200804412200240,
    0x8044404848208888, 0x0000208101020080, 0x4010080084108000, 0x200008208C200140,
    0x020042021049C000, 0x0104010402404002, 0x000022A208204400, 0x5C2001A22A022000,
    0x2821444008021090, 0x0048609010111040, 0x000805B010202120, 0x0082023440110000,
    0x4084001084A00003, 0x0882020100820100, 0x0216800404041240, 0x00A020A202021280,
    0x1020186020384508, 0xC00AC21918300400, 0xA200900088084010, 0x2002080404004008,
    0x8004040020410040, 0x0003054008081802, 0x2008088000420888, 0x102E890000E40251,
    0xD010480800041004, 0x0068B00400080800, 0x0182042482100101, 0xA102004040040100,
    0x0140004200110090, 0x0220040540408812, 0x20245D0040040404, 0x020880821041010A,
    0x2A0404220B004018, 0x0004111110802820, 0x801108C410015200, 0x0000082038004302,
    0x0A04203410140100, 0x0620204243400080, 0x00109000A1000080, 0x0808184040800840,
    0x0001080104200251, 0x1001440444220000, 0x1000288088210042, 0x2101448108480048,
    0x0410034110444000, 0x8000082008588000, 0x1008500408084820, 0xC0820408008111C4,
    0x0420140084100880, 0x002240220104A000, 0x0001010108884400, 0x4188480980420221,
    0x0000000410202206, 0x100240A020820888, 0x00614010310A2480, 0x1025101081140080,
];

#[rustfmt::skip]
const ROOK_MAGICS: [u64; 64] = [
    0x0180008050A04008, 0x0240100040022006, 0x1080200080081000, 0x0280100080080084,
    0x0200040811200200, 0x0700040001000248, 0x0C80020001000080, 0x0200120088440021,
    0x408180008040022C, 0xC000C00050002000, 0x0801001104200444, 0x0011001000090020,
    0x1001001100080004, 0x00A0808004000200, 0x0001000100040200, 0x144600086082010C,
    0x4000820021004202, 0x4310004000402000, 0x0020008020881000, 0x0060808010000800,
    0x02B1010010060800, 0x0004008004020080, 0x009004000801A210, 0x200202001040850C,
    0x0018800080204000, 0x4680400080200082, 0x0000100280200081, 0x0020080080100080,
    0x0801080100050110, 0x4220020080040080, 0x900A000200413488, 0x02211102000CA444,
    0x0004400394800020, 0x8040008040802000, 0x4000802008801004, 0x8018200812004200,
    0x4400040080800800, 0x0002001002000409, 0x0400101184000268, 0x0000104082000724,
    0x4080004060014000, 0x0700500020004000, 0x8100100020008080, 0x8881002010010008,
    0x1805000800050010, 0x4006000204008080, 0x0202000100404080, 0x00A100008041001A,
    0x2100220880410200, 0x0040002010080020, 0x0240802000100080, 0x8191208A90010100,
    0x0000080004008080, 0x0104004002010040, 0x020002085D300400, 0x0480040041008200,
    0x0012A040F1088001, 0x0030102440090081, 0x00001080200A0042, 0x0100201000080501,
    0x0C02001004200802, 0x0011000204000801, 0x0002000800810402, 0x17841C4284002102,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Générateur pseudo-aléatoire xorshift64* (déterministe).
    struct Rng(u64);

    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        /// Nombre « creux » (environ un bit sur huit à 1) : les bons nombres
        /// magiques en ont peu.
        fn sparse(&mut self) -> u64 {
            self.next_u64() & self.next_u64() & self.next_u64()
        }
    }

    /// Cherche, case par case, un nombre magique sans collision gênante, en
    /// tirant des candidats au hasard.
    fn find_magics(directions: &[(i8, i8)], rng: &mut Rng) -> [u64; 64] {
        let mut magics = [0; 64];
        let mut table = vec![0; 4096];
        // `epoch[i] == attempt` signifie que l'entrée `i` a été écrite pendant
        // l'essai en cours : inutile d'effacer la table à chaque essai.
        let mut epoch = vec![0u32; 4096];
        let mut attempt = 0u32;
        for sq in Square::all() {
            let mask = relevant_mask(sq, directions);
            let shift = 64 - mask.count_ones();
            let mut occupancies = Vec::new();
            for_each_subset(mask, |occupied| {
                occupancies.push((occupied, sliding_attacks(sq, occupied, directions)));
            });
            magics[sq.index()] = loop {
                let candidate = rng.sparse();
                // Filtre rapide : un bon candidat amène assez de bits du masque
                // dans l'octet de poids fort.
                if (mask.wrapping_mul(candidate) >> 56).count_ones() < 6 {
                    continue;
                }
                attempt += 1;
                let mut collision = false;
                for &(occupied, attack) in &occupancies {
                    let index = (occupied.wrapping_mul(candidate) >> shift) as usize;
                    if epoch[index] != attempt {
                        epoch[index] = attempt;
                        table[index] = attack;
                    } else if table[index] != attack {
                        collision = true;
                        break;
                    }
                }
                if !collision {
                    break candidate;
                }
            };
        }
        magics
    }

    #[test]
    fn magic_numbers_come_from_the_generator() {
        // La recherche est déterministe : avec la même graine, elle retrouve
        // exactement les constantes (fous d'abord, puis tours).
        let mut rng = Rng(0x5052_494D_455F_4D47);
        assert_eq!(find_magics(&BISHOP_DIRECTIONS, &mut rng), BISHOP_MAGICS);
        assert_eq!(find_magics(&ROOK_DIRECTIONS, &mut rng), ROOK_MAGICS);
    }

    #[test]
    fn tables_have_the_expected_size() {
        // Somme sur les 64 cases de 2^(taille du masque).
        assert_eq!(tables().attacks.len(), 5_248 + 102_400);
    }
}
