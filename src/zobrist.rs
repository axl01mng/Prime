//! Clés de hachage Zobrist.
//!
//! Le hash d'une position est le XOR de clés aléatoires associées à chacun de
//! ses éléments : chaque pièce sur sa case, les droits de roque, la colonne de
//! la prise en passant éventuelle et le trait aux noirs. `make_move` le met à
//! jour incrémentalement (un XOR par élément modifié). Il servira à la table
//! de transposition (v0.4) et à la détection des répétitions.
//!
//! Les clés sont générées à la compilation (SplitMix64, graine fixe).

use crate::types::{CastlingRights, Piece, Square};

struct Keys {
    pieces: [[[u64; 64]; 6]; 2],
    castling: [u64; 16],
    en_passant: [u64; 8],
    black_to_move: u64,
}

static KEYS: Keys = Keys::generate(0x5052_494D_455F_5A42);

/// Clé d'une pièce posée sur une case.
#[inline]
pub fn piece_key(piece: Piece, sq: Square) -> u64 {
    KEYS.pieces[piece.color.index()][piece.kind.index()][sq.index()]
}

/// Clé d'un ensemble de droits de roque.
#[inline]
pub fn castling_key(rights: CastlingRights) -> u64 {
    KEYS.castling[rights.index()]
}

/// Clé de la case de prise en passant (seule sa colonne compte).
#[inline]
pub fn en_passant_key(sq: Square) -> u64 {
    KEYS.en_passant[sq.file() as usize]
}

/// Clé ajoutée lorsque les noirs ont le trait.
#[inline]
pub fn side_key() -> u64 {
    KEYS.black_to_move
}

/// Une étape du générateur SplitMix64 : renvoie (nouvel état, nombre tiré).
const fn splitmix64(state: u64) -> (u64, u64) {
    let state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (state, z ^ (z >> 31))
}

impl Keys {
    const fn generate(seed: u64) -> Keys {
        let mut state = seed;

        let mut pieces = [[[0; 64]; 6]; 2];
        let mut color = 0;
        while color < 2 {
            let mut kind = 0;
            while kind < 6 {
                let mut sq = 0;
                while sq < 64 {
                    let (next, key) = splitmix64(state);
                    state = next;
                    pieces[color][kind][sq] = key;
                    sq += 1;
                }
                kind += 1;
            }
            color += 1;
        }

        // Une clé par droit de roque ; la clé d'un ensemble de droits est le
        // XOR des clés de ses éléments (celle de l'ensemble vide vaut 0).
        let mut single = [0; 4];
        let mut i = 0;
        while i < 4 {
            let (next, key) = splitmix64(state);
            state = next;
            single[i] = key;
            i += 1;
        }
        let mut castling = [0; 16];
        let mut rights = 0;
        while rights < 16 {
            let mut bit = 0;
            while bit < 4 {
                if rights & (1 << bit) != 0 {
                    castling[rights] ^= single[bit];
                }
                bit += 1;
            }
            rights += 1;
        }

        let mut en_passant = [0; 8];
        let mut file = 0;
        while file < 8 {
            let (next, key) = splitmix64(state);
            state = next;
            en_passant[file] = key;
            file += 1;
        }

        let (_, black_to_move) = splitmix64(state);

        Keys {
            pieces,
            castling,
            en_passant,
            black_to_move,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_distinct_and_non_zero() {
        let mut keys: Vec<u64> = KEYS.pieces.iter().flatten().flatten().copied().collect();
        keys.extend(KEYS.en_passant);
        keys.extend(&KEYS.castling[1..]);
        keys.push(KEYS.black_to_move);
        let count = keys.len();
        assert!(!keys.contains(&0));
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
        assert_eq!(KEYS.castling[0], 0);
    }
}
