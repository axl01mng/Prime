//! Types de base : couleurs, types de pièces, pièces, cases, droits de roque
//! et description des quatre roques.

use std::fmt;
use std::ops::{BitOr, Not};

use crate::bitboard::Bitboard;

// ---------------------------------------------------------------------------
// Couleurs
// ---------------------------------------------------------------------------

/// Camp : blancs ou noirs.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    /// Les deux couleurs, blancs d'abord.
    pub const ALL: [Color; 2] = [Color::White, Color::Black];

    /// Index (0 ou 1) dans les tables indexées par couleur.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

impl Not for Color {
    type Output = Color;

    /// Couleur adverse.
    #[inline]
    fn not(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

// ---------------------------------------------------------------------------
// Pièces
// ---------------------------------------------------------------------------

/// Type de pièce, indépendamment de sa couleur.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PieceType {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl PieceType {
    /// Les six types de pièces, du pion au roi.
    pub const ALL: [PieceType; 6] = [
        PieceType::Pawn,
        PieceType::Knight,
        PieceType::Bishop,
        PieceType::Rook,
        PieceType::Queen,
        PieceType::King,
    ];

    /// Pièces possibles lors d'une promotion, de la plus forte à la plus faible.
    pub const PROMOTIONS: [PieceType; 4] = [
        PieceType::Queen,
        PieceType::Rook,
        PieceType::Bishop,
        PieceType::Knight,
    ];

    /// Index (0 à 5) dans les tables indexées par type de pièce.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Lettre minuscule de la pièce (notations FEN et UCI).
    pub const fn to_char(self) -> char {
        match self {
            PieceType::Pawn => 'p',
            PieceType::Knight => 'n',
            PieceType::Bishop => 'b',
            PieceType::Rook => 'r',
            PieceType::Queen => 'q',
            PieceType::King => 'k',
        }
    }

    /// Type de pièce désigné par une lettre, majuscule ou minuscule.
    pub fn from_char(c: char) -> Option<PieceType> {
        match c.to_ascii_lowercase() {
            'p' => Some(PieceType::Pawn),
            'n' => Some(PieceType::Knight),
            'b' => Some(PieceType::Bishop),
            'r' => Some(PieceType::Rook),
            'q' => Some(PieceType::Queen),
            'k' => Some(PieceType::King),
            _ => None,
        }
    }
}

/// Pièce d'une couleur donnée.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceType,
}

impl Piece {
    #[inline]
    pub const fn new(color: Color, kind: PieceType) -> Piece {
        Piece { color, kind }
    }

    /// Caractère FEN : majuscule pour les blancs, minuscule pour les noirs.
    pub fn to_char(self) -> char {
        let c = self.kind.to_char();
        match self.color {
            Color::White => c.to_ascii_uppercase(),
            Color::Black => c,
        }
    }

    /// Pièce désignée par un caractère FEN (`P`, `n`, `K`…).
    pub fn from_char(c: char) -> Option<Piece> {
        let kind = PieceType::from_char(c)?;
        let color = if c.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        Some(Piece::new(color, kind))
    }
}

impl fmt::Display for Piece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_char())
    }
}

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

/// Case de l'échiquier, de 0 (a1) à 63 (h8) : `index = 8 × rangée + colonne`.
///
/// Colonnes (`file`) et rangées (`rank`) sont numérotées de 0 à 7 : la
/// colonne 0 est la colonne a, la rangée 0 est la 1ʳᵉ rangée (côté blancs).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Square(u8);

/// Déclare les constantes `Square::A1` … `Square::H8`.
macro_rules! square_constants {
    ($($name:ident = $index:expr),* $(,)?) => {
        $(pub const $name: Square = Square($index);)*
    };
}

impl Square {
    square_constants! {
        A1 = 0, B1 = 1, C1 = 2, D1 = 3, E1 = 4, F1 = 5, G1 = 6, H1 = 7,
        A2 = 8, B2 = 9, C2 = 10, D2 = 11, E2 = 12, F2 = 13, G2 = 14, H2 = 15,
        A3 = 16, B3 = 17, C3 = 18, D3 = 19, E3 = 20, F3 = 21, G3 = 22, H3 = 23,
        A4 = 24, B4 = 25, C4 = 26, D4 = 27, E4 = 28, F4 = 29, G4 = 30, H4 = 31,
        A5 = 32, B5 = 33, C5 = 34, D5 = 35, E5 = 36, F5 = 37, G5 = 38, H5 = 39,
        A6 = 40, B6 = 41, C6 = 42, D6 = 43, E6 = 44, F6 = 45, G6 = 46, H6 = 47,
        A7 = 48, B7 = 49, C7 = 50, D7 = 51, E7 = 52, F7 = 53, G7 = 54, H7 = 55,
        A8 = 56, B8 = 57, C8 = 58, D8 = 59, E8 = 60, F8 = 61, G8 = 62, H8 = 63,
    }

    /// Case d'index `index` (de 0 à 63).
    #[inline]
    pub const fn new(index: u8) -> Square {
        debug_assert!(index < 64);
        Square(index)
    }

    /// Case de colonne `file` et de rangée `rank` (de 0 à 7 chacune).
    #[inline]
    pub const fn from_coords(file: u8, rank: u8) -> Square {
        debug_assert!(file < 8 && rank < 8);
        Square(rank * 8 + file)
    }

    /// Index de la case, pour indexer les tables.
    #[inline]
    pub const fn index(self) -> usize {
        // Le masque ne change rien (l'index est toujours < 64), mais il permet
        // au compilateur de supprimer les contrôles de bornes sur les tables
        // de 64 éléments.
        (self.0 & 63) as usize
    }

    /// Colonne : 0 pour a … 7 pour h.
    #[inline]
    pub const fn file(self) -> u8 {
        self.0 & 7
    }

    /// Rangée : 0 pour la 1ʳᵉ rangée … 7 pour la 8ᵉ.
    #[inline]
    pub const fn rank(self) -> u8 {
        self.0 >> 3
    }

    /// Bitboard ne contenant que cette case.
    #[inline]
    pub const fn bb(self) -> Bitboard {
        1u64 << self.0
    }

    /// Case décalée de `delta` index (+8 : une rangée vers le haut, +1 : une
    /// colonne vers la droite). L'appelant garantit que le résultat reste sur
    /// l'échiquier.
    #[inline]
    pub const fn offset(self, delta: i8) -> Square {
        Square::new((self.0 as i8 + delta) as u8)
    }

    /// Lit une case en notation algébrique (`"e4"`).
    pub fn parse(text: &str) -> Option<Square> {
        match *text.as_bytes() {
            [file @ b'a'..=b'h', rank @ b'1'..=b'8'] => {
                Some(Square::from_coords(file - b'a', rank - b'1'))
            }
            _ => None,
        }
    }

    /// Les 64 cases, de a1 à h8.
    pub fn all() -> impl Iterator<Item = Square> {
        (0..64).map(Square)
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = (b'a' + self.file()) as char;
        let rank = (b'1' + self.rank()) as char;
        write!(f, "{file}{rank}")
    }
}

impl fmt::Debug for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

// ---------------------------------------------------------------------------
// Droits de roque
// ---------------------------------------------------------------------------

/// Droits de roque, sur 4 bits (un par roque).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct CastlingRights(u8);

impl CastlingRights {
    pub const NONE: CastlingRights = CastlingRights(0);
    /// Petit roque blanc (`K` en FEN).
    pub const WHITE_KINGSIDE: CastlingRights = CastlingRights(1);
    /// Grand roque blanc (`Q`).
    pub const WHITE_QUEENSIDE: CastlingRights = CastlingRights(2);
    /// Petit roque noir (`k`).
    pub const BLACK_KINGSIDE: CastlingRights = CastlingRights(4);
    /// Grand roque noir (`q`).
    pub const BLACK_QUEENSIDE: CastlingRights = CastlingRights(8);
    pub const ALL: CastlingRights = CastlingRights(15);

    /// Index de 0 à 15, pour les tables (clés Zobrist).
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Vrai si tous les droits de `other` sont présents.
    #[inline]
    pub const fn contains(self, other: CastlingRights) -> bool {
        self.0 & other.0 == other.0
    }

    /// Droits restants une fois ceux de `other` retirés.
    #[inline]
    pub const fn without(self, other: CastlingRights) -> CastlingRights {
        CastlingRights(self.0 & !other.0)
    }

    /// Droits perdus lorsqu'une pièce quitte ou atteint `sq` : déplacer le roi
    /// ou une tour depuis sa case initiale, ou prendre une tour sur sa case
    /// initiale, supprime le ou les roques correspondants.
    #[inline]
    pub fn lost_on(sq: Square) -> CastlingRights {
        CASTLING_LOSS[sq.index()]
    }
}

impl BitOr for CastlingRights {
    type Output = CastlingRights;

    #[inline]
    fn bitor(self, other: CastlingRights) -> CastlingRights {
        CastlingRights(self.0 | other.0)
    }
}

impl fmt::Display for CastlingRights {
    /// Notation FEN : `KQkq`, un sous-ensemble, ou `-`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("-");
        }
        let letters = [
            (CastlingRights::WHITE_KINGSIDE, 'K'),
            (CastlingRights::WHITE_QUEENSIDE, 'Q'),
            (CastlingRights::BLACK_KINGSIDE, 'k'),
            (CastlingRights::BLACK_QUEENSIDE, 'q'),
        ];
        for (right, letter) in letters {
            if self.contains(right) {
                write!(f, "{letter}")?;
            }
        }
        Ok(())
    }
}

/// Droits perdus selon la case touchée (voir [`CastlingRights::lost_on`]).
static CASTLING_LOSS: [CastlingRights; 64] = {
    let white_both = CastlingRights::WHITE_KINGSIDE.0 | CastlingRights::WHITE_QUEENSIDE.0;
    let black_both = CastlingRights::BLACK_KINGSIDE.0 | CastlingRights::BLACK_QUEENSIDE.0;
    let mut table = [CastlingRights::NONE; 64];
    table[Square::E1.index()] = CastlingRights(white_both);
    table[Square::H1.index()] = CastlingRights::WHITE_KINGSIDE;
    table[Square::A1.index()] = CastlingRights::WHITE_QUEENSIDE;
    table[Square::E8.index()] = CastlingRights(black_both);
    table[Square::H8.index()] = CastlingRights::BLACK_KINGSIDE;
    table[Square::A8.index()] = CastlingRights::BLACK_QUEENSIDE;
    table
};

// ---------------------------------------------------------------------------
// Roques
// ---------------------------------------------------------------------------

/// Description d'un roque (échecs classiques) : trajets du roi et de la tour,
/// et conditions sur les cases intermédiaires.
#[derive(Copy, Clone, Debug)]
pub struct CastlingMove {
    /// Droit de roque nécessaire.
    pub right: CastlingRights,
    /// Petit roque (`true`) ou grand roque (`false`).
    pub kingside: bool,
    pub king_from: Square,
    pub king_to: Square,
    pub rook_from: Square,
    pub rook_to: Square,
    /// Cases qui doivent être vides (entre le roi et la tour).
    pub empty: Bitboard,
    /// Cases traversées ou atteintes par le roi, qui ne doivent pas être
    /// attaquées. La case de départ n'y figure pas : roquer en échec est
    /// interdit de toute façon.
    pub safe: Bitboard,
}

/// Les quatre roques, indexés par `[couleur][0 = petit roque, 1 = grand roque]`.
pub static CASTLING_MOVES: [[CastlingMove; 2]; 2] = [
    [
        CastlingMove {
            right: CastlingRights::WHITE_KINGSIDE,
            kingside: true,
            king_from: Square::E1,
            king_to: Square::G1,
            rook_from: Square::H1,
            rook_to: Square::F1,
            empty: Square::F1.bb() | Square::G1.bb(),
            safe: Square::F1.bb() | Square::G1.bb(),
        },
        CastlingMove {
            right: CastlingRights::WHITE_QUEENSIDE,
            kingside: false,
            king_from: Square::E1,
            king_to: Square::C1,
            rook_from: Square::A1,
            rook_to: Square::D1,
            empty: Square::B1.bb() | Square::C1.bb() | Square::D1.bb(),
            safe: Square::C1.bb() | Square::D1.bb(),
        },
    ],
    [
        CastlingMove {
            right: CastlingRights::BLACK_KINGSIDE,
            kingside: true,
            king_from: Square::E8,
            king_to: Square::G8,
            rook_from: Square::H8,
            rook_to: Square::F8,
            empty: Square::F8.bb() | Square::G8.bb(),
            safe: Square::F8.bb() | Square::G8.bb(),
        },
        CastlingMove {
            right: CastlingRights::BLACK_QUEENSIDE,
            kingside: false,
            king_from: Square::E8,
            king_to: Square::C8,
            rook_from: Square::A8,
            rook_to: Square::D8,
            empty: Square::B8.bb() | Square::C8.bb() | Square::D8.bb(),
            safe: Square::C8.bb() | Square::D8.bb(),
        },
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_coordinates_and_notation() {
        assert_eq!(Square::E4.file(), 4);
        assert_eq!(Square::E4.rank(), 3);
        assert_eq!(Square::from_coords(7, 7), Square::H8);
        assert_eq!(Square::E4.to_string(), "e4");
        assert_eq!(Square::parse("a1"), Some(Square::A1));
        assert_eq!(Square::parse("h8"), Some(Square::H8));
        assert_eq!(Square::parse("i1"), None);
        assert_eq!(Square::parse("e9"), None);
        assert_eq!(Square::parse("e"), None);
        assert_eq!(Square::all().count(), 64);
    }

    #[test]
    fn piece_characters() {
        for c in "PNBRQKpnbrqk".chars() {
            assert_eq!(Piece::from_char(c).map(Piece::to_char), Some(c));
        }
        assert_eq!(Piece::from_char('x'), None);
        assert_eq!(
            Piece::from_char('n'),
            Some(Piece::new(Color::Black, PieceType::Knight))
        );
    }

    #[test]
    fn castling_rights_notation_and_loss() {
        assert_eq!(CastlingRights::ALL.to_string(), "KQkq");
        assert_eq!(CastlingRights::NONE.to_string(), "-");
        let rights = CastlingRights::ALL.without(CastlingRights::lost_on(Square::E1));
        assert_eq!(rights.to_string(), "kq");
        let rights = CastlingRights::ALL.without(CastlingRights::lost_on(Square::A8));
        assert_eq!(rights.to_string(), "KQk");
        assert!(CastlingRights::lost_on(Square::D4).is_empty());
    }
}
