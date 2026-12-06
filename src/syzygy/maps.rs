//! Tables de numérotation des positions dans les fichiers Syzygy, calculées
//! une fois pour toutes à la première consultation.
//!
//! Un fichier range ses valeurs dans l'ordre d'un index qui numérote les
//! positions de son matériel, symétries comprises : le premier groupe de
//! pièces (les deux rois et une pièce unique, les deux rois seuls, ou les pions
//! de tête) est ramené dans un coin de l'échiquier, puis chaque groupe de
//! pièces identiques est compté par combinaisons de cases.

use std::sync::OnceLock;

/// Tables de numérotation.
pub(super) struct Maps {
    /// Cases a2 à h7 numérotées de 47 à 0, des bords vers le centre et du bas
    /// vers le haut : le pion de tête est celui de plus grand numéro.
    pub pawns: [usize; 64],
    /// Cases sous la diagonale a1-h8, numérotées de 0 à 27.
    pub b1h1h7: [usize; 64],
    /// Cases du triangle a1-d1-d4 : de 0 à 5 sous la diagonale, de 6 à 9 sur
    /// la diagonale.
    pub a1d1d4: [usize; 64],
    /// Les 462 placements légaux des deux rois, le premier dans le triangle
    /// a1-d1-d4 (et le second pas au-dessus de la diagonale quand le premier
    /// est dessus) : `kk[a1d1d4[premier]][second]`.
    pub kk: [[usize; 64]; 10],
    /// `binomial[k][n]` : nombre de façons de choisir k cases parmi n.
    pub binomial: [[u64; 64]; 7],
    /// Début de l'index des pions de tête, selon leur nombre et la case du
    /// premier (colonnes a à d).
    pub lead_pawn_idx: [[u64; 64]; 6],
    /// Nombre de placements des pions de tête, selon leur nombre et la colonne
    /// du premier (a à d).
    pub lead_pawns_size: [[u64; 4]; 6],
}

/// Différence entre la rangée et la colonne : 0 sur la diagonale a1-h8,
/// négative en dessous, positive au-dessus.
#[inline]
pub(super) fn off_diagonal(sq: usize) -> i32 {
    (sq / 8) as i32 - (sq % 8) as i32
}

/// Les tables, calculées au premier appel.
pub(super) fn maps() -> &'static Maps {
    static MAPS: OnceLock<Box<Maps>> = OnceLock::new();
    MAPS.get_or_init(build)
}

// Boucles sur les numéros de cases, comme dans la référence (Stockfish).
#[allow(clippy::needless_range_loop)]
fn build() -> Box<Maps> {
    let mut maps = Box::new(Maps {
        pawns: [0; 64],
        b1h1h7: [0; 64],
        a1d1d4: [0; 64],
        kk: [[0; 64]; 10],
        binomial: [[0; 64]; 7],
        lead_pawn_idx: [[0; 64]; 6],
        lead_pawns_size: [[0; 4]; 6],
    });

    let mut code = 0;
    for sq in 0..64 {
        if off_diagonal(sq) < 0 {
            maps.b1h1h7[sq] = code;
            code += 1;
        }
    }

    // Triangle a1-d1-d4 : les cases sous la diagonale d'abord, celles de la
    // diagonale ensuite.
    let mut diagonal = Vec::new();
    code = 0;
    for sq in 0..=27 {
        if off_diagonal(sq) < 0 && sq % 8 <= 3 {
            maps.a1d1d4[sq] = code;
            code += 1;
        } else if off_diagonal(sq) == 0 && sq % 8 <= 3 {
            diagonal.push(sq);
        }
    }
    for sq in diagonal {
        maps.a1d1d4[sq] = code;
        code += 1;
    }

    // Les deux rois. Les cases hors du triangle valent 0 dans `a1d1d4`, comme
    // b1 : seule b1 compte pour le numéro 0.
    let adjacent =
        |a: usize, b: usize| (a / 8).abs_diff(b / 8) <= 1 && (a % 8).abs_diff(b % 8) <= 1;
    let mut both_on_diagonal = Vec::new();
    code = 0;
    for idx in 0..10 {
        for s1 in 0..=27 {
            if maps.a1d1d4[s1] != idx || (idx == 0 && s1 != 1) {
                continue;
            }
            for s2 in 0..64 {
                if adjacent(s1, s2) {
                    continue; // rois voisins, ou sur la même case
                } else if off_diagonal(s1) == 0 && off_diagonal(s2) > 0 {
                    continue; // le premier sur la diagonale, le second au-dessus
                } else if off_diagonal(s1) == 0 && off_diagonal(s2) == 0 {
                    both_on_diagonal.push((idx, s2));
                } else {
                    maps.kk[idx][s2] = code;
                    code += 1;
                }
            }
        }
    }
    for (idx, s2) in both_on_diagonal {
        maps.kk[idx][s2] = code;
        code += 1;
    }
    debug_assert_eq!(code, 462);

    // Coefficients binomiaux, par le triangle de Pascal.
    maps.binomial[0][0] = 1;
    for n in 1..64 {
        for k in 0..7.min(n + 1) {
            maps.binomial[k][n] = if k > 0 {
                maps.binomial[k - 1][n - 1]
            } else {
                0
            } + if k < n { maps.binomial[k][n - 1] } else { 0 };
        }
    }

    // Pions : numérotation des cases, puis index des pions de tête (jusqu'à
    // 5, pour les tables à 7 pièces).
    let mut available: i64 = 47;
    for lead in 1..=5 {
        for file in 0..4 {
            let mut idx = 0;
            for rank in 1..=6 {
                let sq = rank * 8 + file;
                if lead == 1 {
                    maps.pawns[sq] = available as usize;
                    maps.pawns[sq ^ 7] = (available - 1) as usize;
                    available -= 2;
                }
                maps.lead_pawn_idx[lead][sq] = idx;
                idx += maps.binomial[lead - 1][maps.pawns[sq]];
            }
            maps.lead_pawns_size[lead][file] = idx;
        }
    }
    maps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_kings_have_462_placements() {
        let maps = maps();
        let max = maps.kk.iter().flatten().max().copied().unwrap();
        assert_eq!(max, 461);
        // b1 (numéro 0), puis la diagonale a1-d4 en dernier.
        assert_eq!(maps.a1d1d4[1], 0);
        assert_eq!(maps.a1d1d4[0], 6);
        assert_eq!(maps.a1d1d4[27], 9);
    }

    #[test]
    fn binomials_and_pawn_squares() {
        let maps = maps();
        assert_eq!(maps.binomial[2][62], 62 * 61 / 2);
        assert_eq!(maps.binomial[5][63], 7_028_847);
        // a2 est la case la plus « à l'écart », e7 la plus centrale.
        assert_eq!(maps.pawns[8], 47);
        assert_eq!(maps.pawns[15], 46);
        assert_eq!(maps.pawns[52], 0);
        // Un pion de tête seul : 6 rangées par colonne.
        assert_eq!(maps.lead_pawns_size[1], [6; 4]);
    }
}
