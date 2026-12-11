//! Tri des coups.
//!
//! L'élagage alpha-bêta coupe d'autant plus tôt que le meilleur coup est
//! essayé en premier. L'ordre retenu :
//! 1. le coup de la table de transposition (le meilleur coup trouvé lors
//!    d'une recherche précédente de la même position) ;
//! 2. les prises et les promotions en dame qui ne perdent pas de matériel
//!    une fois les échanges joués (voir [`super::see`]), par MVV-LVA (« most
//!    valuable victim, least valuable attacker ») : d'abord la victime la
//!    plus précieuse, et à victime égale l'attaquant le moins précieux ;
//! 3. les deux coups killers du demi-coup ([`Killers`]) : des coups
//!    tranquilles qui ont provoqué une coupure dans une position voisine,
//!    au même éloignement de la racine ;
//! 4. les autres coups tranquilles, par note d'historique : les coups qui
//!    coupent souvent d'abord ([`History`]), surtout s'ils coupent souvent
//!    après les deux derniers coups de la ligne ([`ContinuationHistory`]) ;
//! 5. les prises qui perdent du matériel, par MVV-LVA : la pièce prise est
//!    défendue, et vaut moins que celle qui prend ;
//! 6. les sous-promotions tranquilles, presque toujours inutiles.
//!
//! Les coups sont tirés un par un (tri par sélection paresseux) : après une
//! coupure, les coups restants n'ont jamais besoin d'être triés.

use super::see::see_ge;
use crate::board::Board;
use crate::eval::piece_value;
use crate::moves::{Move, MoveList, MAX_MOVES};
use crate::search::MAX_PLY;
use crate::types::{Color, PieceType};

/// Note du coup de la table de transposition.
const TT_MOVE: i32 = 1 << 30;

/// Base des prises et promotions, au-dessus de tous les coups tranquilles.
const TACTICAL: i32 = 1 << 20;

/// Notes des deux coups killers : sous les prises, au-dessus de toute note
/// d'historique.
const FIRST_KILLER: i32 = TACTICAL - 1;
const SECOND_KILLER: i32 = TACTICAL - 2;

/// Base des prises qui perdent du matériel, sous toutes les notes
/// d'historique.
const BAD_TACTICAL: i32 = -(1 << 19);

/// Note d'une sous-promotion tranquille, sous toutes les autres.
const UNDERPROMOTION: i32 = -TACTICAL;

/// Plafond, en valeur absolue, des notes d'historique.
pub const HISTORY_MAX: i32 = 16_384;

/// Aucun coup killer.
pub const NO_KILLERS: [Move; 2] = [Move::NULL; 2];

/// Vrai pour une prise ou une promotion en dame : les coups examinés par la
/// recherche de quiescence. Les autres coups sont dits tranquilles.
#[inline]
pub fn is_tactical(mv: Move) -> bool {
    mv.is_capture() || mv.promotion() == Some(PieceType::Queen)
}

/// Note MVV-LVA d'une prise ou d'une promotion en dame : 16 fois le gain
/// matériel immédiat (valeur de la victime, plus celui de la promotion), moins
/// le rang de l'attaquant (pion 0 … roi 5).
pub fn mvv_lva(board: &Board, mv: Move) -> i32 {
    let attacker = board
        .piece_on(mv.from())
        .expect("une pièce sur la case de départ")
        .kind;
    let victim = if mv.is_en_passant() {
        piece_value(PieceType::Pawn)
    } else {
        board
            .piece_on(mv.to())
            .map_or(0, |piece| piece_value(piece.kind))
    };
    let promotion = match mv.promotion() {
        Some(PieceType::Queen) => piece_value(PieceType::Queen) - piece_value(PieceType::Pawn),
        _ => 0,
    };
    16 * (victim + promotion) - attacker.index() as i32
}

/// Coups killers : pour chaque demi-coup depuis la racine, les deux derniers
/// coups tranquilles qui y ont provoqué une coupure bêta. Les positions
/// atteintes au même demi-coup se ressemblent souvent (elles ne diffèrent que
/// par un coup un peu plus haut dans l'arbre) : la réfutation de l'une
/// réfute souvent l'autre.
pub struct Killers {
    moves: [[Move; 2]; MAX_PLY],
}

impl Killers {
    pub fn new() -> Killers {
        Killers {
            moves: [NO_KILLERS; MAX_PLY],
        }
    }

    /// Oublie tous les coups killers.
    pub fn clear(&mut self) {
        self.moves = [NO_KILLERS; MAX_PLY];
    }

    /// Les deux coups killers du demi-coup `ply`, le plus récent d'abord
    /// ([`Move::NULL`] si aucun).
    #[inline]
    pub fn get(&self, ply: usize) -> [Move; 2] {
        self.moves[ply]
    }

    /// Le coup tranquille `mv` a provoqué une coupure au demi-coup `ply` : il
    /// devient le premier killer, le précédent passe second.
    #[inline]
    pub fn store(&mut self, ply: usize, mv: Move) {
        let killers = &mut self.moves[ply];
        if killers[0] != mv {
            killers[1] = killers[0];
            killers[0] = mv;
        }
    }
}

impl Default for Killers {
    fn default() -> Killers {
        Killers::new()
    }
}

/// Historique des coups tranquilles : une note par camp et par couple (case de
/// départ, case d'arrivée). Elle monte quand le coup provoque une coupure
/// bêta, et baisse quand il a été essayé sans succès avant le coup qui a
/// coupé. Contrairement aux killers, elle vaut pour tout l'arbre.
pub struct History {
    table: Box<[[[i32; 64]; 64]; 2]>,
}

impl History {
    pub fn new() -> History {
        History {
            table: Box::new([[[0; 64]; 64]; 2]),
        }
    }

    /// Remet toutes les notes à zéro.
    pub fn clear(&mut self) {
        self.table.iter_mut().flatten().for_each(|row| row.fill(0));
    }

    /// Note du coup `mv` joué par `color`, entre `-HISTORY_MAX` et
    /// `HISTORY_MAX`.
    #[inline]
    pub fn get(&self, color: Color, mv: Move) -> i32 {
        self.table[color.index()][mv.from().index()][mv.to().index()]
    }

    /// Le coup tranquille `best`, joué par `color`, a provoqué une coupure à
    /// la profondeur `depth` : sa note monte, celles des coups tranquilles
    /// `tried` essayés avant lui baissent d'autant. Plus la recherche est
    /// profonde, plus le signal compte.
    pub fn update(&mut self, color: Color, best: Move, tried: &[Move], depth: u32) {
        let bonus = history_bonus(depth);
        self.apply(color, best, bonus);
        for &mv in tried {
            self.apply(color, mv, -bonus);
        }
    }

    /// Ajoute `bonus` à la note de `mv`, en l'amortissant à l'approche du
    /// plafond : la note reste toujours entre `-HISTORY_MAX` et
    /// `HISTORY_MAX`, et les coupures récentes pèsent plus que les anciennes.
    #[inline]
    fn apply(&mut self, color: Color, mv: Move, bonus: i32) {
        let entry = &mut self.table[color.index()][mv.from().index()][mv.to().index()];
        *entry += bonus - *entry * bonus.abs() / HISTORY_MAX;
    }
}

impl Default for History {
    fn default() -> History {
        History::new()
    }
}

/// Un coup tel que le voit l'historique des suites : la pièce jouée (couleur
/// comprise) et sa case d'arrivée.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PieceTo(u16);

/// Nombre de valeurs de [`PieceTo`] : 12 pièces × 64 cases.
const PIECE_TO: usize = 12 * 64;

impl PieceTo {
    /// Le coup `mv`, pas encore joué dans `board`.
    #[inline]
    pub fn of(board: &Board, mv: Move) -> PieceTo {
        let piece = board
            .piece_on(mv.from())
            .expect("une pièce sur la case de départ");
        let piece = piece.color.index() * 6 + piece.kind.index();
        PieceTo((piece * 64 + mv.to().index()) as u16)
    }

    #[inline]
    fn index(self) -> usize {
        usize::from(self.0)
    }
}

/// Historique des suites de coups (« continuation history ») : une note par
/// couple (coup joué plus haut dans la ligne, coup tranquille). Avec le
/// dernier coup de l'adversaire, elle dit quelles réponses lui conviennent ;
/// avec l'avant-dernier coup, joué par le même camp, quels coups le
/// prolongent bien. Elle monte et baisse comme [`History`], mais distingue
/// les situations que l'historique simple confond.
pub struct ContinuationHistory {
    /// `PIECE_TO` lignes (le coup précédent) de `PIECE_TO` notes.
    table: Vec<i16>,
}

impl ContinuationHistory {
    pub fn new() -> ContinuationHistory {
        ContinuationHistory {
            table: vec![0; PIECE_TO * PIECE_TO],
        }
    }

    /// Note du coup `mv` joué après `previous`, entre `-HISTORY_MAX` et
    /// `HISTORY_MAX`.
    #[inline]
    pub fn get(&self, previous: PieceTo, mv: PieceTo) -> i32 {
        i32::from(self.table[previous.index() * PIECE_TO + mv.index()])
    }

    /// Après `previous`, le coup tranquille `best` a provoqué une coupure à la
    /// profondeur `depth`, après l'échec des coups tranquilles `tried`.
    pub fn update(
        &mut self,
        previous: PieceTo,
        best: PieceTo,
        tried: impl IntoIterator<Item = PieceTo>,
        depth: u32,
    ) {
        let bonus = history_bonus(depth);
        self.apply(previous, best, bonus);
        for mv in tried {
            self.apply(previous, mv, -bonus);
        }
    }

    #[inline]
    fn apply(&mut self, previous: PieceTo, mv: PieceTo, bonus: i32) {
        let entry = &mut self.table[previous.index() * PIECE_TO + mv.index()];
        let value = i32::from(*entry);
        *entry = (value + bonus - value * bonus.abs() / HISTORY_MAX) as i16;
    }
}

impl Default for ContinuationHistory {
    fn default() -> ContinuationHistory {
        ContinuationHistory::new()
    }
}

/// Ce que les historiques disent des coups tranquilles d'un nœud :
/// l'historique simple, et l'historique des suites pour le dernier et
/// l'avant-dernier coup de la ligne (s'il y en a : aucun avant la racine,
/// aucun pour un coup nul).
#[derive(Copy, Clone)]
pub struct HistoryView<'a> {
    pub history: &'a History,
    pub continuation: &'a ContinuationHistory,
    pub previous: [Option<PieceTo>; 2],
}

impl<'a> HistoryView<'a> {
    /// L'historique simple seul.
    pub fn plain(history: &'a History) -> HistoryView<'a> {
        static EMPTY: std::sync::OnceLock<ContinuationHistory> = std::sync::OnceLock::new();
        HistoryView {
            history,
            continuation: EMPTY.get_or_init(ContinuationHistory::new),
            previous: [None; 2],
        }
    }

    /// Note du coup tranquille `mv` : la somme des historiques.
    #[inline]
    pub fn quiet_score(&self, board: &Board, mv: Move) -> i32 {
        let mut score = self.history.get(board.side_to_move(), mv);
        if self.previous.iter().any(Option::is_some) {
            let piece_to = PieceTo::of(board, mv);
            for &previous in self.previous.iter().flatten() {
                score += self.continuation.get(previous, piece_to);
            }
        }
        score
    }
}

/// Bonus d'historique d'une coupure à la profondeur `depth` : 16 × depth²,
/// plafonné à 1024 (profondeur 8) ; paramètres
/// [`super::params::history_bonus_scale`] et
/// [`super::params::history_bonus_max`].
#[inline]
fn history_bonus(depth: u32) -> i32 {
    let depth = depth as i32;
    (super::params::history_bonus_scale() * depth * depth).min(super::params::history_bonus_max())
}

/// Note d'un coup : plus elle est haute, plus tôt il est essayé.
#[inline]
fn score(
    board: &Board,
    mv: Move,
    tt_move: Option<Move>,
    killers: [Move; 2],
    history: &HistoryView,
) -> i32 {
    if tt_move == Some(mv) {
        TT_MOVE
    } else if is_tactical(mv) {
        let base = if see_ge(board, mv, 0) {
            TACTICAL
        } else {
            BAD_TACTICAL
        };
        base + mvv_lva(board, mv)
    } else if mv == killers[0] {
        FIRST_KILLER
    } else if mv == killers[1] {
        SECOND_KILLER
    } else if mv.is_promotion() {
        UNDERPROMOTION
    } else {
        history.quiet_score(board, mv)
    }
}

/// Coups notés, rendus du meilleur au moins bon.
pub struct MovePicker {
    moves: MoveList,
    scores: [i32; MAX_MOVES],
    next: usize,
}

impl MovePicker {
    /// Tous les coups de `moves` : le coup `tt_move` (s'il en fait partie)
    /// d'abord, puis les prises, les `killers`, et les coups tranquilles
    /// selon `history`.
    pub fn new(
        board: &Board,
        moves: &MoveList,
        tt_move: Option<Move>,
        killers: [Move; 2],
        history: &HistoryView,
    ) -> MovePicker {
        let mut picker = MovePicker::empty();
        for &mv in moves.iter() {
            picker.push(mv, score(board, mv, tt_move, killers, history));
        }
        picker
    }

    /// Seulement les prises et promotions en dame, par MVV-LVA (recherche de
    /// quiescence).
    pub fn tactical(board: &Board, moves: &MoveList) -> MovePicker {
        let mut picker = MovePicker::empty();
        for &mv in moves.iter().filter(|&&mv| is_tactical(mv)) {
            picker.push(mv, mvv_lva(board, mv));
        }
        picker
    }

    fn empty() -> MovePicker {
        MovePicker {
            moves: MoveList::new(),
            scores: [0; MAX_MOVES],
            next: 0,
        }
    }

    #[inline]
    fn push(&mut self, mv: Move, score: i32) {
        self.scores[self.moves.len()] = score;
        self.moves.push(mv);
    }
}

impl Iterator for MovePicker {
    type Item = Move;

    /// Le meilleur coup restant. À note égale, l'ordre de la génération est
    /// conservé.
    fn next(&mut self) -> Option<Move> {
        let remaining = &self.scores[self.next..self.moves.len()];
        let (offset, _) = remaining
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|&(_, &score)| score)?;
        let best = self.next + offset;
        // Décale les coups intermédiaires d'un cran plutôt que d'échanger :
        // les coups de même note gardent leur ordre relatif.
        self.moves[self.next..=best].rotate_right(1);
        self.scores[self.next..=best].rotate_right(1);
        let mv = self.moves[self.next];
        self.next += 1;
        Some(mv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(board: &Board, text: &str) -> Move {
        board
            .parse_uci_move(text)
            .unwrap_or_else(|| panic!("coup illégal : {text}"))
    }

    fn pick(
        board: &Board,
        tt_move: Option<Move>,
        killers: [Move; 2],
        history: &History,
    ) -> Vec<String> {
        let history = HistoryView::plain(history);
        MovePicker::new(board, &board.legal_moves(), tt_move, killers, &history)
            .map(|mv| mv.to_string())
            .collect()
    }

    /// Ordre des coups de `fen` ; un killer vide ("") est `Move::NULL`.
    fn order_with(
        fen: &str,
        tt_move: Option<&str>,
        killers: [&str; 2],
        history: &History,
    ) -> Vec<String> {
        let board = Board::from_fen(fen).unwrap();
        let tt_move = tt_move.map(|text| parse(&board, text));
        let killers = killers.map(|text| {
            if text.is_empty() {
                Move::NULL
            } else {
                parse(&board, text)
            }
        });
        pick(&board, tt_move, killers, history)
    }

    fn order(fen: &str, tt_move: Option<&str>) -> Vec<String> {
        order_with(fen, tt_move, ["", ""], &History::new())
    }

    // Les blancs peuvent prendre la dame d5 avec le pion e4, le cavalier c3
    // ou la dame d1 ; ou prendre le pion b5 avec le cavalier c3 ou le fou e2.
    const CAPTURES: &str = "4k3/8/8/1p1q4/4P3/2N5/4B3/3QK3 w - - 0 1";

    #[test]
    fn most_valuable_victim_then_least_valuable_attacker() {
        let moves = order(CAPTURES, None);
        assert_eq!(&moves[..5], ["e4d5", "c3d5", "d1d5", "c3b5", "e2b5"]);
        // Puis les coups tranquilles.
        let board = Board::from_fen(CAPTURES).unwrap();
        for text in &moves[5..] {
            assert!(!parse(&board, text).is_capture(), "{text}");
        }
    }

    #[test]
    fn losing_captures_come_after_the_quiet_moves() {
        // Dxd5 perd la dame contre le pion défendu par e6 : la prise est
        // essayée après tous les coups tranquilles.
        let fen = "4k3/8/4p3/3p4/8/8/8/3QK3 w - - 0 1";
        let moves = order(fen, None);
        assert_eq!(moves.last().unwrap(), "d1d5");
        let board = Board::from_fen(fen).unwrap();
        for text in &moves[..moves.len() - 1] {
            assert!(!parse(&board, text).is_capture(), "{text}");
        }
    }

    #[test]
    fn the_tt_move_comes_first() {
        let moves = order(CAPTURES, Some("e1f2"));
        assert_eq!(moves[0], "e1f2");
        assert_eq!(moves[1], "e4d5");
        assert_eq!(moves.len(), order(CAPTURES, None).len());
    }

    #[test]
    fn killers_come_after_captures_and_before_other_quiet_moves() {
        let moves = order_with(CAPTURES, None, ["c3a4", "e2h5"], &History::new());
        assert_eq!(&moves[5..7], ["c3a4", "e2h5"]);
        // Un killer qui est aussi le coup de la table n'apparaît qu'une fois.
        let moves = order_with(CAPTURES, Some("c3a4"), ["c3a4", ""], &History::new());
        assert_eq!(moves[0], "c3a4");
        assert_eq!(moves.iter().filter(|mv| *mv == "c3a4").count(), 1);
        // Un killer venu d'une autre position, et illégal ici, est ignoré.
        let e4 = parse(&Board::startpos(), "e2e4");
        let board = Board::from_fen(CAPTURES).unwrap();
        assert_eq!(
            pick(&board, None, [e4, Move::NULL], &History::new()),
            order(CAPTURES, None)
        );
    }

    #[test]
    fn history_orders_the_quiet_moves() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let a4 = parse(&board, "c3a4");
        let h5 = parse(&board, "e2h5");
        let f2 = parse(&board, "e1f2");
        let mut history = History::new();
        // h5 a coupé à la profondeur 4 après l'échec de f2 ; puis a4 a coupé
        // à la profondeur 2.
        history.update(Color::White, h5, &[f2], 4);
        history.update(Color::White, a4, &[], 2);
        assert!(history.get(Color::White, h5) > history.get(Color::White, a4));
        assert!(history.get(Color::White, f2) < 0);
        assert_eq!(history.get(Color::Black, h5), 0);
        let moves = order_with(CAPTURES, None, ["", ""], &history);
        assert_eq!(&moves[5..7], ["e2h5", "c3a4"]);
        assert_eq!(moves.last().unwrap(), "e1f2");
        // Les killers passent avant l'historique.
        let moves = order_with(CAPTURES, None, ["c3b1", ""], &history);
        assert_eq!(&moves[5..8], ["c3b1", "e2h5", "c3a4"]);
        history.clear();
        assert_eq!(history.get(Color::White, h5), 0);
    }

    #[test]
    fn history_scores_stay_bounded() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let a4 = parse(&board, "c3a4");
        let f2 = parse(&board, "e1f2");
        let mut history = History::new();
        for _ in 0..1000 {
            history.update(Color::White, a4, &[f2], 20);
        }
        assert!(history.get(Color::White, a4) <= HISTORY_MAX);
        assert!(history.get(Color::White, a4) > HISTORY_MAX * 9 / 10);
        assert!(history.get(Color::White, f2) >= -HISTORY_MAX);
        assert!(history.get(Color::White, f2) < -HISTORY_MAX * 9 / 10);
        // Une coupure dans l'autre sens ramène la note vers zéro.
        history.update(Color::White, f2, &[a4], 8);
        assert!(history.get(Color::White, a4) < HISTORY_MAX * 9 / 10);
    }

    #[test]
    fn continuation_history_depends_on_the_previous_move() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let [a4, h5, f2] = ["c3a4", "e2h5", "e1f2"].map(|text| parse(&board, text));
        let [a4, h5, f2] = [a4, h5, f2].map(|mv| PieceTo::of(&board, mv));
        // Deux coups précédents des noirs, vus de la position après eux : on
        // se contente ici de deux valeurs distinctes.
        let black = Board::from_fen("4k3/8/8/1p1q4/4P3/2N5/4B3/3QK3 b - - 0 1").unwrap();
        let qd6 = PieceTo::of(&black, parse(&black, "d5d6"));
        let ke7 = PieceTo::of(&black, parse(&black, "e8e7"));
        let mut continuation = ContinuationHistory::new();
        // Après Dd6, h5 a coupé après l'échec de f2.
        continuation.update(qd6, h5, [f2], 6);
        assert!(continuation.get(qd6, h5) > 0);
        assert!(continuation.get(qd6, f2) < 0);
        assert_eq!(continuation.get(qd6, a4), 0);
        // Après Re7, rien n'est connu.
        assert_eq!(continuation.get(ke7, h5), 0);
        // Les notes restent bornées.
        for _ in 0..1000 {
            continuation.update(ke7, a4, [f2], 20);
        }
        assert!(continuation.get(ke7, a4) <= HISTORY_MAX);
        assert!(continuation.get(ke7, f2) >= -HISTORY_MAX);

        // La note d'un coup tranquille additionne les historiques.
        let mut history = History::new();
        history.update(Color::White, parse(&board, "e2h5"), &[], 4);
        let view = HistoryView {
            history: &history,
            continuation: &continuation,
            previous: [Some(qd6), None],
        };
        let h5_move = parse(&board, "e2h5");
        assert_eq!(
            view.quiet_score(&board, h5_move),
            history.get(Color::White, h5_move) + continuation.get(qd6, h5)
        );
        assert_eq!(
            HistoryView::plain(&history).quiet_score(&board, h5_move),
            history.get(Color::White, h5_move)
        );
    }

    #[test]
    fn killers_keep_the_two_most_recent_cutoffs() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let [a4, h5, f2] = ["c3a4", "e2h5", "e1f2"].map(|text| parse(&board, text));
        let mut killers = Killers::new();
        assert_eq!(killers.get(3), NO_KILLERS);
        killers.store(3, a4);
        killers.store(3, h5);
        assert_eq!(killers.get(3), [h5, a4]);
        // Un coup déjà premier killer ne prend pas les deux places.
        killers.store(3, h5);
        assert_eq!(killers.get(3), [h5, a4]);
        killers.store(3, f2);
        assert_eq!(killers.get(3), [f2, h5]);
        assert_eq!(killers.get(4), NO_KILLERS);
        killers.clear();
        assert_eq!(killers.get(3), NO_KILLERS);
    }

    #[test]
    fn promotions() {
        // Promotion en dame avant les coups tranquilles, sous-promotions à la
        // fin ; la prise-promotion en dame d'abord.
        let moves = order("1r2k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
        assert_eq!(&moves[..2], ["a7b8q", "a7a8q"]);
        assert_eq!(moves[moves.len() - 3..], ["a7a8r", "a7a8b", "a7a8n"]);
        // Les prises-sous-promotions restent des prises (victime : une tour).
        let b8n = moves.iter().position(|mv| mv == "a7b8n").unwrap();
        let king = moves.iter().position(|mv| mv.starts_with("e1")).unwrap();
        assert!(b8n < king);
    }

    #[test]
    fn en_passant_takes_a_pawn() {
        let board = Board::from_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
        let mv = parse(&board, "e5d6");
        assert_eq!(mvv_lva(&board, mv), 16 * 100);
    }

    #[test]
    fn tactical_picker_keeps_captures_and_queen_promotions() {
        let board = Board::from_fen(CAPTURES).unwrap();
        let moves: Vec<String> = MovePicker::tactical(&board, &board.legal_moves())
            .map(|mv| mv.to_string())
            .collect();
        assert_eq!(moves, ["e4d5", "c3d5", "d1d5", "c3b5", "e2b5"]);
    }
}
