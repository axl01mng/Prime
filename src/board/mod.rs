//! Le plateau de jeu.
//!
//! La position est représentée de deux façons complémentaires, toujours
//! maintenues ensemble :
//! - des bitboards par type de pièce et par couleur, pour la génération des
//!   coups et le calcul des attaques ;
//! - un tableau de 64 cases (« mailbox »), pour savoir immédiatement quelle
//!   pièce occupe une case.
//!
//! Le plateau conserve aussi l'historique nécessaire pour annuler les coups
//! (`unmake_move`), ainsi qu'un hash Zobrist mis à jour incrémentalement.

mod fen;
mod makemove;

pub use fen::{FenError, STARTPOS_FEN};

use std::fmt;

use crate::attacks::{bishop_attacks, king_attacks, knight_attacks, pawn_attacks, rook_attacks};
use crate::bitboard::{lsb, squares, Bitboard};
use crate::moves::Move;
use crate::types::{CastlingRights, Color, Piece, PieceType, Square};
use crate::zobrist;

/// Ce que `make_move` sauvegarde pour que `unmake_move` puisse restaurer la
/// position : tout ce qui ne se déduit pas du coup lui-même.
#[derive(Copy, Clone, Debug)]
struct Undo {
    mv: Move,
    captured: Option<Piece>,
    castling: CastlingRights,
    ep_square: Option<Square>,
    halfmove_clock: u32,
    hash: u64,
}

/// Position d'échecs complète.
#[derive(Clone)]
pub struct Board {
    /// Pièces par type, les deux couleurs confondues.
    pieces: [Bitboard; 6],
    /// Pièces par couleur.
    colors: [Bitboard; 2],
    /// Pièce posée sur chaque case.
    mailbox: [Option<Piece>; 64],
    side_to_move: Color,
    castling: CastlingRights,
    /// Case de prise en passant. Elle n'est renseignée que si un pion peut
    /// effectivement y prendre (au moins pseudo-légalement), pour que deux
    /// positions identiques aient toujours le même hash.
    ep_square: Option<Square>,
    /// Demi-coups depuis la dernière prise ou le dernier coup de pion (règle
    /// des 50 coups).
    halfmove_clock: u32,
    fullmove_number: u32,
    hash: u64,
    history: Vec<Undo>,
}

impl Board {
    /// Plateau vide, sans roi : état intermédiaire de la lecture d'une FEN.
    fn empty() -> Board {
        Board {
            pieces: [0; 6],
            colors: [0; 2],
            mailbox: [None; 64],
            side_to_move: Color::White,
            castling: CastlingRights::NONE,
            ep_square: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            hash: 0,
            history: Vec::with_capacity(256),
        }
    }

    /// Position initiale.
    pub fn startpos() -> Board {
        Board::from_fen(STARTPOS_FEN).expect("la FEN de la position initiale est valide")
    }

    // --- Accesseurs --------------------------------------------------------

    #[inline]
    pub fn side_to_move(&self) -> Color {
        self.side_to_move
    }

    #[inline]
    pub fn castling_rights(&self) -> CastlingRights {
        self.castling
    }

    #[inline]
    pub fn ep_square(&self) -> Option<Square> {
        self.ep_square
    }

    #[inline]
    pub fn halfmove_clock(&self) -> u32 {
        self.halfmove_clock
    }

    #[inline]
    pub fn fullmove_number(&self) -> u32 {
        self.fullmove_number
    }

    /// Hash Zobrist de la position.
    #[inline]
    pub fn hash(&self) -> u64 {
        self.hash
    }

    /// Pièce posée sur `sq`, s'il y en a une.
    #[inline]
    pub fn piece_on(&self, sq: Square) -> Option<Piece> {
        self.mailbox[sq.index()]
    }

    /// Pièces d'un type donné, des deux couleurs.
    #[inline]
    pub fn pieces(&self, kind: PieceType) -> Bitboard {
        self.pieces[kind.index()]
    }

    /// Toutes les pièces d'une couleur.
    #[inline]
    pub fn colors(&self, color: Color) -> Bitboard {
        self.colors[color.index()]
    }

    /// Pièces d'une couleur et d'un type donnés.
    #[inline]
    pub fn colored_pieces(&self, color: Color, kind: PieceType) -> Bitboard {
        self.pieces[kind.index()] & self.colors[color.index()]
    }

    /// Toutes les cases occupées.
    #[inline]
    pub fn occupied(&self) -> Bitboard {
        self.colors[0] | self.colors[1]
    }

    /// Vrai si `color` a au moins une pièce autre que son roi et ses pions.
    #[inline]
    pub fn has_non_pawn_material(&self, color: Color) -> bool {
        let pawns_and_kings = self.pieces(PieceType::Pawn) | self.pieces(PieceType::King);
        self.colors(color) & !pawns_and_kings != 0
    }

    /// Dernier coup joué ([`Move::NULL`] pour un coup nul), s'il y en a un
    /// depuis la position chargée.
    #[inline]
    pub fn last_move(&self) -> Option<Move> {
        self.history.last().map(|undo| undo.mv)
    }

    /// Case du roi de `color`.
    #[inline]
    pub fn king_square(&self, color: Color) -> Square {
        lsb(self.colored_pieces(color, PieceType::King))
    }

    // --- Attaques ----------------------------------------------------------

    /// Toutes les pièces, des deux camps, qui attaquent `sq` quand les cases
    /// occupées sont `occupied`. L'occupation est un paramètre (et non celle du
    /// plateau) pour pouvoir simuler un coup, comme pour la prise en passant.
    #[inline]
    pub fn attackers_to(&self, sq: Square, occupied: Bitboard) -> Bitboard {
        let queens = self.pieces(PieceType::Queen);
        // Un pion noir attaque `sq` s'il se trouve sur une case qu'attaquerait
        // un pion blanc posé en `sq`, et réciproquement.
        (pawn_attacks(Color::White, sq) & self.colored_pieces(Color::Black, PieceType::Pawn))
            | (pawn_attacks(Color::Black, sq) & self.colored_pieces(Color::White, PieceType::Pawn))
            | (knight_attacks(sq) & self.pieces(PieceType::Knight))
            | (king_attacks(sq) & self.pieces(PieceType::King))
            | (bishop_attacks(sq, occupied) & (self.pieces(PieceType::Bishop) | queens))
            | (rook_attacks(sq, occupied) & (self.pieces(PieceType::Rook) | queens))
    }

    /// Vrai si `sq` est attaquée par une pièce du camp `by`, avec l'occupation
    /// `occupied`. Les tests les moins coûteux sont faits en premier.
    #[inline]
    pub fn is_attacked_by(&self, sq: Square, by: Color, occupied: Bitboard) -> bool {
        let attackers = self.colors(by);
        let queens = self.pieces(PieceType::Queen);
        (pawn_attacks(!by, sq) & self.pieces(PieceType::Pawn) & attackers) != 0
            || (knight_attacks(sq) & self.pieces(PieceType::Knight) & attackers) != 0
            || (king_attacks(sq) & self.pieces(PieceType::King) & attackers) != 0
            || (bishop_attacks(sq, occupied)
                & (self.pieces(PieceType::Bishop) | queens)
                & attackers)
                != 0
            || (rook_attacks(sq, occupied) & (self.pieces(PieceType::Rook) | queens) & attackers)
                != 0
    }

    /// Pièces adverses qui mettent en échec le roi du camp au trait.
    pub fn checkers(&self) -> Bitboard {
        let us = self.side_to_move;
        self.attackers_to(self.king_square(us), self.occupied()) & self.colors(!us)
    }

    /// Vrai si le camp au trait est en échec.
    pub fn in_check(&self) -> bool {
        let us = self.side_to_move;
        self.is_attacked_by(self.king_square(us), !us, self.occupied())
    }

    // --- Règles de nulle -----------------------------------------------------

    /// Vrai si la position courante est déjà apparue dans la partie (coups
    /// joués depuis la position chargée).
    ///
    /// Seules les positions où le même camp avait le trait sont comparées (un
    /// demi-coup sur deux), et seulement depuis la dernière prise ou le dernier
    /// coup de pion : ces coups sont irréversibles, aucune position antérieure
    /// ne peut se reproduire. La comparaison porte sur le hash Zobrist, qui
    /// inclut les droits de roque et la prise en passant.
    pub fn is_repetition(&self) -> bool {
        let reversible = (self.halfmove_clock as usize).min(self.history.len());
        // `history[len - i].hash` est le hash de la position d'il y a i demi-coups.
        (4..=reversible)
            .step_by(2)
            .any(|plies_ago| self.history[self.history.len() - plies_ago].hash == self.hash)
    }

    /// Vrai si une position, la position courante ou une autre, s'est déjà
    /// répétée depuis la dernière prise ou le dernier coup de pion.
    pub fn has_repeated(&self) -> bool {
        let reversible = (self.halfmove_clock as usize).min(self.history.len());
        // Hash de la position d'il y a `plies_ago` demi-coups.
        let hash = |plies_ago: usize| match plies_ago {
            0 => self.hash,
            _ => self.history[self.history.len() - plies_ago].hash,
        };
        (0..=reversible).any(|later| {
            (later + 4..=reversible)
                .step_by(2)
                .any(|earlier| hash(earlier) == hash(later))
        })
    }

    /// Nombre de fois où la position courante est déjà apparue dans la
    /// partie, depuis la dernière prise ou le dernier coup de pion : 2 ou
    /// plus, elle en est à sa troisième occurrence, et la partie est nulle.
    pub fn repetitions(&self) -> usize {
        let reversible = (self.halfmove_clock as usize).min(self.history.len());
        (4..=reversible)
            .step_by(2)
            .filter(|&plies_ago| self.history[self.history.len() - plies_ago].hash == self.hash)
            .count()
    }

    /// Vrai si aucun camp ne peut mater : rois seuls, ou un seul fou ou
    /// cavalier en tout.
    pub fn insufficient_material(&self) -> bool {
        let heavy = self.pieces(PieceType::Pawn)
            | self.pieces(PieceType::Rook)
            | self.pieces(PieceType::Queen);
        let minors = self.pieces(PieceType::Knight) | self.pieces(PieceType::Bishop);
        heavy == 0 && minors.count_ones() <= 1
    }

    /// Hash Zobrist recalculé entièrement. Le hash courant est maintenu
    /// incrémentalement ; les deux doivent toujours coïncider.
    pub fn compute_hash(&self) -> u64 {
        let mut hash = 0;
        for sq in squares(self.occupied()) {
            if let Some(piece) = self.piece_on(sq) {
                hash ^= zobrist::piece_key(piece, sq);
            }
        }
        hash ^= zobrist::castling_key(self.castling);
        if let Some(ep) = self.ep_square {
            hash ^= zobrist::en_passant_key(ep);
        }
        if self.side_to_move == Color::Black {
            hash ^= zobrist::side_key();
        }
        hash
    }

    // --- Modifications élémentaires (le hash n'est pas mis à jour) ---------

    #[inline]
    fn add_piece(&mut self, piece: Piece, sq: Square) {
        debug_assert!(self.mailbox[sq.index()].is_none(), "case {sq} déjà occupée");
        let bb = sq.bb();
        self.pieces[piece.kind.index()] |= bb;
        self.colors[piece.color.index()] |= bb;
        self.mailbox[sq.index()] = Some(piece);
    }

    #[inline]
    fn remove_piece(&mut self, sq: Square) -> Piece {
        let piece = self.mailbox[sq.index()]
            .take()
            .expect("remove_piece : case vide");
        let bb = sq.bb();
        self.pieces[piece.kind.index()] ^= bb;
        self.colors[piece.color.index()] ^= bb;
        piece
    }

    #[inline]
    fn move_piece(&mut self, from: Square, to: Square) -> Piece {
        debug_assert!(self.mailbox[to.index()].is_none(), "case {to} déjà occupée");
        let piece = self.mailbox[from.index()]
            .take()
            .expect("move_piece : case de départ vide");
        let bb = from.bb() | to.bb();
        self.pieces[piece.kind.index()] ^= bb;
        self.colors[piece.color.index()] ^= bb;
        self.mailbox[to.index()] = Some(piece);
        piece
    }
}

impl PartialEq for Board {
    /// Deux plateaux sont égaux s'ils décrivent la même position : pièces,
    /// trait, roques, prise en passant et compteurs. L'historique des coups
    /// n'est pas comparé.
    fn eq(&self, other: &Board) -> bool {
        self.pieces == other.pieces
            && self.colors == other.colors
            && self.mailbox == other.mailbox
            && self.side_to_move == other.side_to_move
            && self.castling == other.castling
            && self.ep_square == other.ep_square
            && self.halfmove_clock == other.halfmove_clock
            && self.fullmove_number == other.fullmove_number
            && self.hash == other.hash
    }
}

impl Eq for Board {}

impl Default for Board {
    fn default() -> Board {
        Board::startpos()
    }
}

impl fmt::Debug for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Board(\"{}\")", self.to_fen())
    }
}

impl fmt::Display for Board {
    /// Diagramme ASCII (blancs en bas), suivi de la FEN et du hash.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SEPARATOR: &str = "  +---+---+---+---+---+---+---+---+";
        writeln!(f, "{SEPARATOR}")?;
        for rank in (0..8).rev() {
            write!(f, "{} |", rank + 1)?;
            for file in 0..8 {
                let c = self
                    .piece_on(Square::from_coords(file, rank))
                    .map_or(' ', Piece::to_char);
                write!(f, " {c} |")?;
            }
            writeln!(f)?;
            writeln!(f, "{SEPARATOR}")?;
        }
        writeln!(f, "    a   b   c   d   e   f   g   h")?;
        writeln!(f)?;
        writeln!(f, "FEN:  {}", self.to_fen())?;
        write!(f, "Hash: {:016x}", self.hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(board: &mut Board, moves: &str) {
        for text in moves.split_whitespace() {
            let mv = board
                .parse_uci_move(text)
                .unwrap_or_else(|| panic!("coup illégal : {text}"));
            board.make_move(mv);
        }
    }

    #[test]
    fn knights_going_back_and_forth_repeat_the_position() {
        let mut board = Board::startpos();
        play(&mut board, "g1f3 g8f6 f3g1");
        assert!(!board.is_repetition());
        play(&mut board, "f6g8");
        assert!(board.is_repetition());
        // La position suivante n'est apparue qu'une fois (après g1f3).
        play(&mut board, "g1f3");
        assert!(board.is_repetition());
        play(&mut board, "b8c6");
        assert!(!board.is_repetition());
    }

    #[test]
    fn history_starts_at_the_loaded_position() {
        // Le compteur de la FEN (50) dépasse l'historique disponible : seuls
        // les coups joués depuis le chargement sont examinés.
        let mut board = Board::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 50 80").unwrap();
        assert!(!board.is_repetition());
        play(&mut board, "a1a2 e8e7 a2a1");
        assert!(!board.is_repetition());
        play(&mut board, "e7e8");
        assert!(board.is_repetition());
    }

    #[test]
    fn a_pawn_move_resets_the_window() {
        let mut board = Board::startpos();
        play(&mut board, "g1f3 g8f6 e2e4 f6g8 f3g1 g8f6");
        assert!(!board.is_repetition());
        // Même position qu'après e2e4 : 4 demi-coups depuis le coup de pion.
        play(&mut board, "g1f3");
        assert_eq!(board.halfmove_clock(), 4);
        assert!(board.is_repetition());
    }

    #[test]
    fn castling_rights_are_part_of_the_position() {
        // Même placement, mais les blancs ont perdu leurs droits de roque en
        // déplaçant le roi : ce n'est pas une répétition.
        let mut board =
            Board::from_fen("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1").unwrap();
        play(&mut board, "e1f1 e8f8 f1e1 f8e8");
        assert!(!board.is_repetition());
        play(&mut board, "e1f1 e8f8 f1e1 f8e8");
        assert!(board.is_repetition());
    }
}
