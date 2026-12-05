//! Jouer et annuler un coup.

use super::{Board, Undo};
use crate::attacks::{bishop_attacks, knight_attacks, pawn_attacks, rook_attacks};
use crate::moves::Move;
use crate::types::{CastlingMove, CastlingRights, Color, Piece, PieceType, Square, CASTLING_MOVES};
use crate::zobrist;

impl Board {
    /// Joue `mv`, qui doit être légal dans la position courante (typiquement
    /// issu de la génération des coups).
    pub fn make_move(&mut self, mv: Move) {
        let us = self.side_to_move;
        let them = !us;
        let from = mv.from();
        let to = mv.to();
        let piece =
            self.mailbox[from.index()].expect("make_move : aucune pièce sur la case de départ");
        debug_assert_eq!(
            piece.color, us,
            "make_move : {mv} déplace une pièce adverse"
        );

        // La pièce prise est sur la case d'arrivée, sauf en passant : le pion
        // pris est alors à côté de la case d'arrivée.
        let capture_square = if mv.is_en_passant() {
            en_passant_victim(to, us)
        } else {
            to
        };
        let captured = if mv.is_capture() {
            self.mailbox[capture_square.index()]
        } else {
            None
        };
        debug_assert_eq!(
            mv.is_capture(),
            captured.is_some(),
            "make_move : drapeau de prise incohérent pour {mv}"
        );

        self.history.push(Undo {
            mv,
            captured,
            castling: self.castling,
            ep_square: self.ep_square,
            halfmove_clock: self.halfmove_clock,
            hash: self.hash,
        });

        let mut hash = self.hash ^ zobrist::side_key();
        if let Some(ep) = self.ep_square.take() {
            hash ^= zobrist::en_passant_key(ep);
        }
        self.halfmove_clock += 1;

        // 1. Retirer la pièce prise.
        if let Some(victim) = captured {
            self.remove_piece(capture_square);
            hash ^= zobrist::piece_key(victim, capture_square);
            self.halfmove_clock = 0;
        }

        // 2. Déplacer la pièce, remplacée par la pièce choisie en cas de promotion.
        self.remove_piece(from);
        hash ^= zobrist::piece_key(piece, from);
        let placed = match mv.promotion() {
            Some(kind) => Piece::new(us, kind),
            None => piece,
        };
        self.add_piece(placed, to);
        hash ^= zobrist::piece_key(placed, to);

        // 3. Effets propres aux coups de pion et au roque.
        match piece.kind {
            PieceType::Pawn => {
                self.halfmove_clock = 0;
                // Après une avance de deux cases, la case sautée devient la case
                // de prise en passant, si un pion adverse peut y prendre.
                if mv.is_double_push() {
                    let ep = Square::new((from.index() + to.index()) as u8 / 2);
                    if pawn_attacks(us, ep) & self.colored_pieces(them, PieceType::Pawn) != 0 {
                        self.ep_square = Some(ep);
                        hash ^= zobrist::en_passant_key(ep);
                    }
                }
            }
            PieceType::King if mv.is_castle() => {
                let castling = castling_move(us, mv);
                let rook = self.move_piece(castling.rook_from, castling.rook_to);
                hash ^= zobrist::piece_key(rook, castling.rook_from)
                    ^ zobrist::piece_key(rook, castling.rook_to);
            }
            _ => {}
        }

        // 4. Droits de roque : perdus quand le roi ou une tour quitte sa case
        //    initiale, ou quand une tour y est prise.
        let castling = self
            .castling
            .without(CastlingRights::lost_on(from) | CastlingRights::lost_on(to));
        if castling != self.castling {
            hash ^= zobrist::castling_key(self.castling) ^ zobrist::castling_key(castling);
            self.castling = castling;
        }

        if us == Color::Black {
            self.fullmove_number += 1;
        }
        self.side_to_move = them;
        self.hash = hash;
    }

    /// Annule `mv`, qui doit être le dernier coup joué avec [`Board::make_move`].
    pub fn unmake_move(&mut self, mv: Move) {
        let undo = self
            .history
            .pop()
            .expect("unmake_move : aucun coup à annuler");
        debug_assert_eq!(
            undo.mv, mv,
            "unmake_move : {mv} n'est pas le dernier coup joué"
        );

        let us = !self.side_to_move; // le camp qui avait joué `mv`
        let from = mv.from();
        let to = mv.to();

        // Ramener la pièce sur sa case de départ (un pion en cas de promotion).
        let moved = self.remove_piece(to);
        let original = if mv.is_promotion() {
            Piece::new(us, PieceType::Pawn)
        } else {
            moved
        };
        self.add_piece(original, from);

        if mv.is_castle() {
            let castling = castling_move(us, mv);
            self.move_piece(castling.rook_to, castling.rook_from);
        }

        if let Some(victim) = undo.captured {
            let capture_square = if mv.is_en_passant() {
                en_passant_victim(to, us)
            } else {
                to
            };
            self.add_piece(victim, capture_square);
        }

        if us == Color::Black {
            self.fullmove_number -= 1;
        }
        self.side_to_move = us;
        self.castling = undo.castling;
        self.ep_square = undo.ep_square;
        self.halfmove_clock = undo.halfmove_clock;
        self.hash = undo.hash;
    }

    /// Joue le coup nul : le trait passe à l'adversaire sans qu'aucune pièce
    /// ne bouge. Interdit en échec (le roi resterait en prise). Sert à
    /// l'élagage par coup nul de la recherche.
    ///
    /// Le compteur des 50 coups repart de zéro : un coup nul n'est pas un vrai
    /// coup, et les positions qui le précèdent ne doivent pas compter pour les
    /// répétitions ([`Board::is_repetition`] ne remonte pas plus loin que ce
    /// compteur).
    pub fn make_null_move(&mut self) {
        debug_assert!(
            !self.in_check(),
            "make_null_move : le camp au trait est en échec"
        );
        self.history.push(Undo {
            mv: Move::NULL,
            captured: None,
            castling: self.castling,
            ep_square: self.ep_square,
            halfmove_clock: self.halfmove_clock,
            hash: self.hash,
        });
        let mut hash = self.hash ^ zobrist::side_key();
        if let Some(ep) = self.ep_square.take() {
            hash ^= zobrist::en_passant_key(ep);
        }
        self.halfmove_clock = 0;
        self.side_to_move = !self.side_to_move;
        self.hash = hash;
    }

    /// Annule le coup nul, qui doit être le dernier coup joué.
    pub fn unmake_null_move(&mut self) {
        let undo = self
            .history
            .pop()
            .expect("unmake_null_move : aucun coup à annuler");
        debug_assert!(
            undo.mv.is_null(),
            "unmake_null_move : le dernier coup joué n'est pas le coup nul"
        );
        self.side_to_move = !self.side_to_move;
        self.ep_square = undo.ep_square;
        self.halfmove_clock = undo.halfmove_clock;
        self.hash = undo.hash;
    }

    /// Vrai si le coup légal `mv` met le roi adverse en échec, sans le
    /// jouer : échec direct de la pièce qui arrive (de la tour, pour un
    /// roque), ou échec à la découverte d'une pièce à longue portée que le
    /// coup démasque (prise en passant comprise).
    pub fn gives_check(&self, mv: Move) -> bool {
        let us = self.side_to_move;
        let king = self.king_square(!us);
        let from = mv.from();
        let to = mv.to();
        let moved = self
            .piece_on(from)
            .expect("une pièce sur la case de départ")
            .kind;
        // Cases occupées après le coup, et pièces du camp `us` restées en
        // place.
        let mut occupied = (self.occupied() ^ from.bb()) | to.bb();
        let mut unmoved = self.colors(us) & !from.bb();
        // La pièce qui arrive, et sa case.
        let mut piece = mv.promotion().unwrap_or(moved);
        let mut square = to;
        if mv.is_en_passant() {
            occupied ^= en_passant_victim(to, us).bb();
        } else if mv.is_castle() {
            let castling = castling_move(us, mv);
            occupied = (occupied ^ castling.rook_from.bb()) | castling.rook_to.bb();
            unmoved &= !castling.rook_from.bb();
            piece = PieceType::Rook;
            square = castling.rook_to;
        }
        let direct = match piece {
            PieceType::Pawn => pawn_attacks(us, square),
            PieceType::Knight => knight_attacks(square),
            PieceType::Bishop => bishop_attacks(square, occupied),
            PieceType::Rook => rook_attacks(square, occupied),
            PieceType::Queen => bishop_attacks(square, occupied) | rook_attacks(square, occupied),
            PieceType::King => 0,
        };
        if direct & king.bb() != 0 {
            return true;
        }
        let queens = self.pieces(PieceType::Queen);
        let diagonal = (self.pieces(PieceType::Bishop) | queens) & unmoved;
        let straight = (self.pieces(PieceType::Rook) | queens) & unmoved;
        bishop_attacks(king, occupied) & diagonal != 0
            || rook_attacks(king, occupied) & straight != 0
    }
}

/// Case du pion pris en passant quand le camp `us` arrive en `to`.
#[inline]
fn en_passant_victim(to: Square, us: Color) -> Square {
    match us {
        Color::White => to.offset(-8),
        Color::Black => to.offset(8),
    }
}

/// Description du roque `mv` joué par `us`.
#[inline]
fn castling_move(us: Color, mv: Move) -> &'static CastlingMove {
    let side = if mv.kind() == Move::KING_CASTLE { 0 } else { 1 };
    &CASTLING_MOVES[us.index()][side]
}

#[cfg(test)]
mod tests {
    use crate::board::Board;
    use crate::perft::REFERENCE_POSITIONS;
    use crate::types::{Color, Piece, PieceType, Square};

    /// Parcourt l'arbre des coups jusqu'à `depth` en vérifiant à chaque nœud
    /// que le hash incrémental est juste, que `gives_check` prévoit bien les
    /// échecs et que `unmake_move` restaure exactement la position.
    fn check_tree(board: &mut Board, depth: u32) {
        assert_eq!(
            board.hash(),
            board.compute_hash(),
            "hash incrémental faux : {}",
            board.to_fen()
        );
        if depth == 0 {
            return;
        }
        for mv in board.legal_moves().iter().copied() {
            let before = board.clone();
            let check = board.gives_check(mv);
            board.make_move(mv);
            assert_eq!(
                board.in_check(),
                check,
                "gives_check({mv}) faux : {}",
                before.to_fen()
            );
            check_tree(board, depth - 1);
            board.unmake_move(mv);
            assert_eq!(
                *board, before,
                "unmake_move({mv}) n'a pas restauré la position"
            );
        }
    }

    #[test]
    fn make_unmake_restores_position_and_hash() {
        for position in REFERENCE_POSITIONS {
            let mut board = Board::from_fen(position.fen).unwrap();
            check_tree(&mut board, 3);
        }
    }

    #[test]
    fn fen_round_trip_along_random_games() {
        // Parties aléatoires (graine fixe) : après chaque coup, relire la FEN
        // produite doit redonner exactement la même position, hash compris.
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        for position in REFERENCE_POSITIONS {
            let mut board = Board::from_fen(position.fen).unwrap();
            let original = board.clone();
            let mut played = Vec::new();
            for _ in 0..300 {
                let moves = board.legal_moves();
                if moves.is_empty() {
                    break;
                }
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let mv = moves[(seed % moves.len() as u64) as usize];
                board.make_move(mv);
                played.push(mv);
                assert_eq!(board.hash(), board.compute_hash());
                let fen = board.to_fen();
                assert_eq!(
                    Board::from_fen(&fen).unwrap(),
                    board,
                    "aller-retour FEN : {fen}"
                );
            }
            while let Some(mv) = played.pop() {
                board.unmake_move(mv);
            }
            assert_eq!(board, original);
        }
    }

    #[test]
    fn special_moves_update_the_board() {
        let mut board = Board::startpos();
        for text in ["e2e4", "d7d5", "e4e5", "f7f5"] {
            let mv = board.parse_uci_move(text).unwrap();
            board.make_move(mv);
        }
        // Prise en passant : le pion f5 disparaît.
        assert_eq!(board.ep_square(), Some(Square::F6));
        let mv = board.parse_uci_move("e5f6").unwrap();
        assert!(mv.is_en_passant());
        board.make_move(mv);
        assert_eq!(board.piece_on(Square::F5), None);
        assert_eq!(
            board.piece_on(Square::F6),
            Some(Piece::new(Color::White, PieceType::Pawn))
        );
        assert_eq!(
            board.to_fen(),
            "rnbqkbnr/ppp1p1pp/5P2/3p4/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 3"
        );

        // Petit roque blanc : le roi va en g1, la tour en f1, les droits blancs disparaissent.
        let mut board = Board::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        let mv = board.parse_uci_move("e1g1").unwrap();
        assert!(mv.is_castle());
        board.make_move(mv);
        assert_eq!(board.to_fen(), "r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1");

        // Prise de la tour h8 : les noirs perdent le petit roque.
        let mut board = Board::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        board.make_move(board.parse_uci_move("h1h8").unwrap());
        assert_eq!(board.to_fen(), "r3k2R/8/8/8/8/8/8/R3K3 b Qq - 0 1");

        // Promotion avec prise en cavalier.
        let mut board = Board::from_fen("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let mv = board.parse_uci_move("a7b8n").unwrap();
        board.make_move(mv);
        assert_eq!(board.to_fen(), "1N2k3/8/8/8/8/8/8/4K3 b - - 0 1");
        board.unmake_move(mv);
        assert_eq!(board.to_fen(), "1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    }

    #[test]
    fn null_move_passes_the_turn() {
        // Les noirs pourraient prendre en passant : après le coup nul, ce
        // droit disparaît (il ne vaut que pour le coup qui suit l'avance).
        let mut board = Board::from_fen("4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 40").unwrap();
        let before = board.clone();
        board.make_null_move();
        assert_eq!(board.side_to_move(), Color::White);
        assert_eq!(board.ep_square(), None);
        assert_eq!(board.halfmove_clock(), 0);
        assert_eq!(board.hash(), board.compute_hash());
        assert!(board.last_move().unwrap().is_null());
        assert_eq!(board.to_fen(), "4k3/8/8/8/3pP3/8/8/4K3 w - - 0 40");
        board.unmake_null_move();
        assert_eq!(board, before);
    }

    #[test]
    fn repetitions_do_not_reach_across_a_null_move() {
        // Coup nul des blancs, puis la tour noire fait un triangle sur la
        // colonne h pendant que la tour blanche fait un aller-retour : la
        // position de départ revient, blancs au trait. Elle n'a pourtant été
        // reproduite que grâce au coup nul, qui n'est pas un vrai coup.
        let mut board = Board::from_fen("1k5r/8/8/8/8/8/8/R5K1 w - - 0 1").unwrap();
        let start = board.hash();
        board.make_null_move();
        for text in ["h8h6", "a1a2", "h6h7", "a2a1", "h7h8"] {
            board.make_move(board.parse_uci_move(text).unwrap());
        }
        assert_eq!(board.hash(), start);
        assert_eq!(board.halfmove_clock(), 5);
        assert!(!board.is_repetition());
        // Les positions qui suivent le coup nul comptent, elles : les deux
        // tours repartent et reviennent.
        for text in ["a1a2", "h8h7", "a2a1", "h7h8"] {
            board.make_move(board.parse_uci_move(text).unwrap());
        }
        assert!(board.is_repetition());
    }
}
