//! Représentation des coups.
//!
//! Un coup tient sur 16 bits, ce qui permet de le ranger tel quel dans la
//! table de transposition :
//!
//! ```text
//! bits 15..12 : type de coup
//! bits 11..6  : case d'arrivée
//! bits  5..0  : case de départ
//! ```
//!
//! Le type reprend l'encodage du Chess Programming Wiki : le bit 2 (valeur 4)
//! signale une prise, le bit 3 (valeur 8) une promotion. Pour une promotion,
//! les bits 0-1 donnent la pièce choisie (cavalier, fou, tour, dame).

use std::fmt;
use std::ops::{Deref, DerefMut};

use crate::types::{PieceType, Square};

/// Coup encodé sur 16 bits (voir la documentation du module).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Default)]
pub struct Move(u16);

impl Move {
    pub const QUIET: u16 = 0;
    pub const DOUBLE_PUSH: u16 = 1;
    pub const KING_CASTLE: u16 = 2;
    pub const QUEEN_CASTLE: u16 = 3;
    pub const CAPTURE: u16 = 4;
    pub const EN_PASSANT: u16 = 5;
    /// Promotion sans prise ; on y ajoute 0, 1, 2 ou 3 pour cavalier, fou,
    /// tour ou dame.
    pub const PROMOTION: u16 = 8;
    /// Promotion avec prise ; même convention.
    pub const PROMOTION_CAPTURE: u16 = 12;

    /// Coup nul (`a1a1`), jamais légal : sert de valeur sentinelle.
    pub const NULL: Move = Move(0);

    /// Coup de `from` vers `to`, de type `kind` (`Move::QUIET`, `Move::CAPTURE`…).
    #[inline]
    pub const fn new(from: Square, to: Square, kind: u16) -> Move {
        Move((from.index() as u16) | ((to.index() as u16) << 6) | (kind << 12))
    }

    /// Promotion en `piece` (cavalier, fou, tour ou dame), avec ou sans prise.
    #[inline]
    pub fn new_promotion(from: Square, to: Square, piece: PieceType, capture: bool) -> Move {
        let code = match piece {
            PieceType::Knight => 0,
            PieceType::Bishop => 1,
            PieceType::Rook => 2,
            PieceType::Queen => 3,
            _ => panic!("promotion impossible en {piece:?}"),
        };
        let base = if capture {
            Move::PROMOTION_CAPTURE
        } else {
            Move::PROMOTION
        };
        Move::new(from, to, base | code)
    }

    /// Case de départ.
    #[inline]
    pub const fn from(self) -> Square {
        Square::new((self.0 & 63) as u8)
    }

    /// Case d'arrivée.
    #[inline]
    pub const fn to(self) -> Square {
        Square::new(((self.0 >> 6) & 63) as u8)
    }

    /// Type du coup (4 bits).
    #[inline]
    pub const fn kind(self) -> u16 {
        self.0 >> 12
    }

    /// Vrai pour toute prise, y compris en passant et promotion avec prise.
    #[inline]
    pub const fn is_capture(self) -> bool {
        self.kind() & Move::CAPTURE != 0
    }

    #[inline]
    pub const fn is_promotion(self) -> bool {
        self.kind() & Move::PROMOTION != 0
    }

    #[inline]
    pub const fn is_en_passant(self) -> bool {
        self.kind() == Move::EN_PASSANT
    }

    #[inline]
    pub const fn is_castle(self) -> bool {
        self.kind() == Move::KING_CASTLE || self.kind() == Move::QUEEN_CASTLE
    }

    #[inline]
    pub const fn is_double_push(self) -> bool {
        self.kind() == Move::DOUBLE_PUSH
    }

    /// Pièce choisie en cas de promotion.
    #[inline]
    pub const fn promotion(self) -> Option<PieceType> {
        if !self.is_promotion() {
            return None;
        }
        Some(match self.kind() & 3 {
            0 => PieceType::Knight,
            1 => PieceType::Bishop,
            2 => PieceType::Rook,
            _ => PieceType::Queen,
        })
    }

    #[inline]
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }

    /// Valeur brute sur 16 bits.
    #[inline]
    pub const fn to_u16(self) -> u16 {
        self.0
    }

    /// Coup reconstruit depuis sa valeur brute (voir [`Move::to_u16`]). Rien
    /// ne garantit qu'il soit légal : c'est à l'appelant de le vérifier.
    #[inline]
    pub const fn from_u16(raw: u16) -> Move {
        Move(raw)
    }
}

impl fmt::Display for Move {
    /// Notation UCI : `e2e4`, `e7e8q`, `e1g1` pour un roque, `0000` pour le
    /// coup nul.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_null() {
            return f.write_str("0000");
        }
        write!(f, "{}{}", self.from(), self.to())?;
        if let Some(piece) = self.promotion() {
            write!(f, "{}", piece.to_char())?;
        }
        Ok(())
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Nombre maximal de coups dans une position (le record connu est 218).
pub const MAX_MOVES: usize = 256;

/// Liste de coups de capacité fixe, rangée sur la pile : la génération des
/// coups n'alloue jamais de mémoire. S'utilise comme une tranche `[Move]`.
#[derive(Clone)]
pub struct MoveList {
    moves: [Move; MAX_MOVES],
    len: usize,
}

impl MoveList {
    #[inline]
    pub const fn new() -> MoveList {
        MoveList {
            moves: [Move::NULL; MAX_MOVES],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, mv: Move) {
        self.moves[self.len] = mv;
        self.len += 1;
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }
}

impl Default for MoveList {
    fn default() -> MoveList {
        MoveList::new()
    }
}

impl Deref for MoveList {
    type Target = [Move];

    #[inline]
    fn deref(&self) -> &[Move] {
        &self.moves[..self.len]
    }
}

impl DerefMut for MoveList {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Move] {
        &mut self.moves[..self.len]
    }
}

impl<'a> IntoIterator for &'a MoveList {
    type Item = &'a Move;
    type IntoIter = std::slice::Iter<'a, Move>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl fmt::Debug for MoveList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_round_trip() {
        let mv = Move::new(Square::E2, Square::E4, Move::DOUBLE_PUSH);
        assert_eq!(mv.from(), Square::E2);
        assert_eq!(mv.to(), Square::E4);
        assert!(mv.is_double_push());
        assert!(!mv.is_capture() && !mv.is_promotion() && !mv.is_castle());
        assert_eq!(mv.to_string(), "e2e4");

        let promotion = Move::new_promotion(Square::B7, Square::A8, PieceType::Knight, true);
        assert!(promotion.is_promotion() && promotion.is_capture());
        assert_eq!(promotion.promotion(), Some(PieceType::Knight));
        assert_eq!(promotion.to_string(), "b7a8n");

        for piece in PieceType::PROMOTIONS {
            let mv = Move::new_promotion(Square::G2, Square::G1, piece, false);
            assert_eq!(mv.promotion(), Some(piece));
            assert!(!mv.is_capture());
        }

        let en_passant = Move::new(Square::E5, Square::D6, Move::EN_PASSANT);
        assert!(en_passant.is_en_passant() && en_passant.is_capture());
        assert_eq!(en_passant.promotion(), None);

        let castle = Move::new(Square::E8, Square::C8, Move::QUEEN_CASTLE);
        assert!(castle.is_castle() && !castle.is_capture());
        assert_eq!(castle.to_string(), "e8c8");

        assert_eq!(Move::NULL.to_string(), "0000");
        assert!(Move::NULL.is_null());
    }

    #[test]
    fn move_list_behaves_like_a_slice() {
        let mut list = MoveList::new();
        assert!(list.is_empty());
        list.push(Move::new(Square::G1, Square::F3, Move::QUIET));
        list.push(Move::new(Square::E1, Square::G1, Move::KING_CASTLE));
        assert_eq!(list.len(), 2);
        assert!(list[1].is_castle());
        assert_eq!((&list).into_iter().count(), 2);
        list.clear();
        assert!(list.is_empty());
    }
}
