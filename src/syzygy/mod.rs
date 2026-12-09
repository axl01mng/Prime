//! Tables de finales Syzygy.
//!
//! Les tables de Ronald de Man donnent, pour toute position d'au plus 5
//! pièces, rois compris (6 ou 7 avec des fichiers bien plus gros), son
//! résultat exact avec un jeu parfait, et la distance jusqu'au prochain coup
//! qui remet à zéro le compteur des 50 coups (prise ou coup de pion). Les
//! fichiers se téléchargent à part ; l'option UCI `SyzygyPath` indique leur
//! dossier.
//!
//! Le format n'est décrit que par le code de son auteur. Ce module le lit
//! d'après la lecture qu'en fait Stockfish (`tbprobe.cpp`, sous licence GPL
//! version 3 ou ultérieure, comme Prime), réécrite pour le plateau de Prime et
//! sans code `unsafe`. Les en-têtes de tous les fichiers sont décodés dès que
//! les tables sont indiquées (option `SyzygyPath`) : une recherche n'ouvre
//! jamais de fichier. Le reste se lit à la demande, par pages, à travers un
//! cache de taille fixe (voir [`cache`]) : la mémoire occupée ne dépend pas
//! du nombre ni de la taille des tables.
//!
//! - Résultat (fichiers `.rtbw`) : gain, nulle ou perte, avec deux nuances
//!   pour la règle des 50 coups (gain annulé, perte sauvée). Les tables ne
//!   stockent pas toujours la bonne valeur quand une prise gagne (elles en
//!   profitent pour mieux compresser) : la consultation essaie donc d'abord
//!   les prises, qui mènent à des tables plus petites.
//! - Distance (fichiers `.rtbz`) : en demi-coups jusqu'à la prochaine remise
//!   à zéro, ce qui permet de gagner sans tomber dans la règle des 50 coups.
//!   À la racine, Prime ne garde que les coups qui conservent le meilleur
//!   résultat.

mod cache;
mod maps;
mod table;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::ops::Neg;
use std::path::PathBuf;

use crate::bitboard::squares;
use crate::board::Board;
use crate::moves::Move;
use crate::types::{Color, PieceType};
use cache::{PageCache, DEFAULT_CAPACITY};
use table::{Kind, ProbeError, TableFile, TableInfo, MAX_PIECES};

/// Résultat d'une position avec un jeu parfait, du point de vue du camp au
/// trait.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wdl {
    /// Perdu.
    Loss = -2,
    /// Perdu, mais sauvé par la règle des 50 coups.
    BlessedLoss = -1,
    Draw = 0,
    /// Gagné, mais annulé par la règle des 50 coups.
    CursedWin = 1,
    /// Gagné.
    Win = 2,
}

impl Wdl {
    fn from_i32(value: i32) -> Wdl {
        match value {
            i32::MIN..=-2 => Wdl::Loss,
            -1 => Wdl::BlessedLoss,
            0 => Wdl::Draw,
            1 => Wdl::CursedWin,
            _ => Wdl::Win,
        }
    }

    /// Nom anglais, pour les sorties du programme.
    pub fn name(self) -> &'static str {
        match self {
            Wdl::Loss => "loss",
            Wdl::BlessedLoss => "blessed loss",
            Wdl::Draw => "draw",
            Wdl::CursedWin => "cursed win",
            Wdl::Win => "win",
        }
    }
}

impl Neg for Wdl {
    type Output = Wdl;

    fn neg(self) -> Wdl {
        Wdl::from_i32(-(self as i32))
    }
}

/// Distance de rang maximale (deux fois la plus grande distance possible).
pub const MAX_DTZ: i32 = 1 << 18;

/// Un coup de la racine et son rang : plus il est grand, meilleur est le
/// coup. Les gains sûrs se valent ; un gain que la règle des 50 coups
/// menace vaut moins, et de moins en moins à mesure que la distance s'allonge.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RankedMove {
    pub mv: Move,
    pub rank: i32,
}

/// Matériel d'une position : nombre de pièces de chaque type, par couleur.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
struct Material([[u8; 6]; 2]);

impl Material {
    fn of(board: &Board) -> Material {
        let mut counts = [[0; 6]; 2];
        for sq in squares(board.occupied()) {
            if let Some(piece) = board.piece_on(sq) {
                counts[piece.color.index()][piece.kind.index()] += 1;
            }
        }
        Material(counts)
    }

    /// Matériel d'un nom de table (`KRPvKR`) : les blancs à gauche.
    fn from_name(name: &str) -> Option<Material> {
        let (white, black) = name.split_once('v')?;
        let mut counts = [[0; 6]; 2];
        for (color, side) in [white, black].into_iter().enumerate() {
            if !side.starts_with('K') {
                return None;
            }
            for c in side.chars() {
                let kind = PieceType::from_char(c.to_ascii_lowercase())?;
                counts[color][kind.index()] += 1;
            }
            if counts[color][PieceType::King.index()] != 1 {
                return None;
            }
        }
        Some(Material(counts))
    }

    fn swapped(self) -> Material {
        Material([self.0[1], self.0[0]])
    }

    fn piece_count(&self) -> usize {
        self.0.iter().flatten().map(|&n| usize::from(n)).sum()
    }

    fn pawns(&self, color: Color) -> usize {
        usize::from(self.0[color.index()][PieceType::Pawn.index()])
    }

    /// Ce que le matériel dit de la table (les blancs sont à gauche du nom).
    fn table_info(&self) -> TableInfo {
        let (white, black) = (self.pawns(Color::White), self.pawns(Color::Black));
        // Le camp de tête est celui qui a le moins de pions (s'il en a) :
        // les fichiers en compressent mieux.
        let white_leads = black == 0 || (white > 0 && black >= white);
        let has_unique_pieces = self
            .0
            .iter()
            .any(|counts| counts[..PieceType::King.index()].contains(&1));
        TableInfo {
            piece_count: self.piece_count(),
            has_pawns: white + black > 0,
            has_unique_pieces,
            pawn_count: if white_leads {
                [white, black]
            } else {
                [black, white]
            },
            symmetric: self.swapped() == *self,
        }
    }
}

/// Une table : ses deux fichiers, ouverts et leurs en-têtes décodés.
struct TableEntry {
    /// Matériel du nom de la table (blancs à gauche).
    key: Material,
    info: TableInfo,
    #[cfg_attr(not(test), allow(dead_code))]
    wdl_path: PathBuf,
    wdl: TableFile,
    /// Absent si le fichier manque ou s'il est abîmé.
    dtz: Option<TableFile>,
}

impl TableEntry {
    fn file(&self, kind: Kind) -> Option<&TableFile> {
        match kind {
            Kind::Wdl => Some(&self.wdl),
            Kind::Dtz => self.dtz.as_ref(),
        }
    }
}

/// Les tables trouvées dans un ou plusieurs dossiers.
pub struct Tablebases {
    entries: Vec<TableEntry>,
    /// Index d'une table, par matériel des deux couleurs.
    index: HashMap<Material, usize>,
    max_pieces: usize,
    dtz_files: usize,
    /// Pages des fichiers lues pendant les consultations.
    cache: PageCache,
    /// Fichiers trouvés mais impossibles à lire (abîmés, illisibles), avec
    /// la raison.
    errors: Vec<String>,
}

/// Séparateur des dossiers dans `SyzygyPath`, comme pour la variable `PATH`.
#[cfg(windows)]
const PATH_SEPARATOR: char = ';';
#[cfg(not(windows))]
const PATH_SEPARATOR: char = ':';

impl Tablebases {
    /// Cherche les fichiers de tables dans les dossiers de `paths`, séparés
    /// par `;` sous Windows et `:` ailleurs, les ouvre et décode leurs
    /// en-têtes. Une table dont le fichier de résultats est abîmé est écartée
    /// (voir [`Tablebases::errors`]).
    pub fn open(paths: &str) -> Tablebases {
        Tablebases::open_with_cache(paths, DEFAULT_CAPACITY)
    }

    /// Comme [`Tablebases::open`], avec un cache de `cache_bytes` octets.
    fn open_with_cache(paths: &str, cache_bytes: usize) -> Tablebases {
        let mut wdl: HashMap<String, PathBuf> = HashMap::new();
        let mut dtz: HashMap<String, PathBuf> = HashMap::new();
        for dir in paths
            .split(PATH_SEPARATOR)
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            let Ok(listing) = fs::read_dir(dir) else {
                continue;
            };
            for path in listing.flatten().map(|entry| entry.path()) {
                let Some(name) = path.file_stem().and_then(OsStr::to_str) else {
                    continue;
                };
                let found = match path.extension().and_then(OsStr::to_str) {
                    Some("rtbw") => &mut wdl,
                    Some("rtbz") => &mut dtz,
                    _ => continue,
                };
                found.entry(name.to_string()).or_insert(path);
            }
        }

        let mut tables = Tablebases {
            entries: Vec::new(),
            index: HashMap::new(),
            max_pieces: 0,
            dtz_files: 0,
            cache: PageCache::new(cache_bytes),
            errors: Vec::new(),
        };
        let mut next_id = 0;
        let mut open = |path: &PathBuf, kind: Kind, info: &TableInfo, errors: &mut Vec<String>| {
            next_id += 1;
            TableFile::open(path, kind, info, next_id)
                .map_err(|err| errors.push(err))
                .ok()
        };
        let mut names: Vec<_> = wdl.into_iter().collect();
        names.sort();
        for (name, wdl_path) in names {
            let Some(key) = Material::from_name(&name) else {
                continue;
            };
            let info = key.table_info();
            if info.piece_count > MAX_PIECES || tables.index.contains_key(&key) {
                continue;
            }
            let Some(wdl_file) = open(&wdl_path, Kind::Wdl, &info, &mut tables.errors) else {
                continue;
            };
            let dtz_file = dtz
                .remove(&name)
                .and_then(|path| open(&path, Kind::Dtz, &info, &mut tables.errors));
            tables.dtz_files += usize::from(dtz_file.is_some());
            tables.max_pieces = tables.max_pieces.max(info.piece_count);
            let i = tables.entries.len();
            tables.index.insert(key, i);
            tables.index.insert(key.swapped(), i);
            tables.entries.push(TableEntry {
                key,
                info,
                wdl_path,
                wdl: wdl_file,
                dtz: dtz_file,
            });
        }
        tables
    }

    /// Fichiers trouvés mais écartés, avec la raison (un message par
    /// fichier).
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Nombre de tables de résultats trouvées.
    pub fn wdl_files(&self) -> usize {
        self.entries.len()
    }

    /// Nombre de tables de distances trouvées.
    pub fn dtz_files(&self) -> usize {
        self.dtz_files
    }

    /// Nombre de pièces (rois compris) de la plus grande table trouvée.
    pub fn max_pieces(&self) -> usize {
        self.max_pieces
    }

    /// Vrai si la position peut être consultée : pas plus de pièces que la
    /// plus grande table, et aucun droit de roque (les tables n'en ont pas).
    pub fn covers(&self, board: &Board) -> bool {
        board.castling_rights().is_empty()
            && (board.occupied().count_ones() as usize) <= self.max_pieces
    }

    /// Valeur stockée pour `board` dans le fichier `kind` (voir
    /// [`TableFile::probe`]).
    fn probe_table(&self, board: &Board, kind: Kind, wdl: i32) -> Result<i32, ProbeError> {
        let material = Material::of(board);
        if material.piece_count() == 2 {
            return Ok(0); // deux rois seuls
        }
        let &i = self.index.get(&material).ok_or(ProbeError::Broken)?;
        let entry = &self.entries[i];
        let file = entry.file(kind).ok_or(ProbeError::Broken)?;
        // La table est rangée du point de vue des blancs : avec le matériel
        // des noirs, ou les noirs au trait dans une table symétrique, on
        // échange les couleurs.
        let flip =
            material != entry.key || (entry.info.symmetric && board.side_to_move() == Color::Black);
        file.probe(board, &entry.info, flip, wdl, &self.cache)
    }

    /// Résultat de `board`, en essayant d'abord les prises (et, si
    /// `zeroing`, les coups de pion) : la valeur stockée n'est sûre que si
    /// aucune ne fait mieux. Renvoie aussi vrai si le meilleur coup remet le
    /// compteur des 50 coups à zéro, auquel cas la table de distance ne
    /// donne rien d'utile. `None` si une table manque.
    fn search(&self, board: &mut Board, zeroing: bool) -> Option<(i32, bool)> {
        let moves = board.legal_moves();
        let mut best = -2;
        let mut count = 0;
        for &mv in moves.iter() {
            let pawn = board
                .piece_on(mv.from())
                .is_some_and(|piece| piece.kind == PieceType::Pawn);
            if !mv.is_capture() && !(zeroing && pawn) {
                continue;
            }
            count += 1;
            board.make_move(mv);
            let value = self.search(board, false).map(|(value, _)| -value);
            board.unmake_move(mv);
            let value = value?;
            if value > best {
                best = value;
                if value >= 2 {
                    return Some((value, true));
                }
            }
        }
        // Tous les coups sont des prises : la table n'est pas consultée (elle
        // ignore la prise en passant, et sa valeur pourrait être fausse).
        let all_searched = count > 0 && count == moves.len();
        let value = if all_searched {
            best
        } else {
            self.probe_table(board, Kind::Wdl, 0).ok()?
        };
        if best >= value {
            Some((best, best > 0 || all_searched))
        } else {
            Some((value, false))
        }
    }

    /// Résultat de `board` avec un jeu parfait, du point de vue du camp au
    /// trait, ou `None` si la position n'est pas couverte par les tables.
    pub fn probe_wdl(&self, board: &mut Board) -> Option<Wdl> {
        if !self.covers(board) {
            return None;
        }
        self.search(board, false)
            .map(|(value, _)| Wdl::from_i32(value))
    }

    /// Distance en demi-coups jusqu'à la prochaine remise à zéro du
    /// compteur des 50 coups (compteur supposé à zéro), signée comme le
    /// résultat : positive pour un gain, négative pour une perte, 0 pour une
    /// nulle. Au-delà de 100 (en valeur absolue), le gain ou la perte est
    /// annulé par la règle des 50 coups ; -1 : le camp au trait est maté. La
    /// distance peut être plus longue d'un demi-coup que celle annoncée.
    pub fn probe_dtz(&self, board: &mut Board) -> Option<i32> {
        if !self.covers(board) {
            return None;
        }
        self.dtz(board)
    }

    fn dtz(&self, board: &mut Board) -> Option<i32> {
        let (wdl, zeroing_best) = self.search(board, true)?;
        if wdl == 0 {
            return Some(0);
        }
        if zeroing_best {
            return Some(dtz_before_zeroing(wdl));
        }
        match self.probe_table(board, Kind::Dtz, wdl) {
            Ok(dtz) => {
                let cursed = wdl == 1 || wdl == -1;
                Some((dtz + if cursed { 100 } else { 0 }) * wdl.signum())
            }
            Err(ProbeError::Broken) => None,
            // La table ne stocke que l'autre camp au trait : on cherche un
            // demi-coup plus loin le coup qui raccourcit le plus la distance.
            Err(ProbeError::ChangeStm) => {
                let mut min_dtz = i32::MAX;
                for &mv in board.legal_moves().iter() {
                    let zeroing = mv.is_capture()
                        || board
                            .piece_on(mv.from())
                            .is_some_and(|piece| piece.kind == PieceType::Pawn);
                    board.make_move(mv);
                    let probe = if zeroing {
                        self.search(board, false)
                            .map(|(value, _)| -dtz_before_zeroing(value))
                    } else {
                        self.dtz(board).map(|dtz| -dtz)
                    };
                    let mated = board.in_check() && board.legal_moves().is_empty();
                    board.unmake_move(mv);
                    let mut dtz = probe?;
                    if dtz == 1 && mated {
                        min_dtz = 1;
                    }
                    if !zeroing {
                        dtz += dtz.signum();
                    }
                    if dtz < min_dtz && dtz.signum() == wdl.signum() {
                        min_dtz = dtz;
                    }
                }
                // Aucun coup légal : le camp au trait est maté.
                Some(if min_dtz == i32::MAX { -1 } else { min_dtz })
            }
        }
    }

    /// Classe les coups `moves` de la racine par les tables de distance (ou,
    /// à défaut, de résultats). `rule50` : la règle des 50 coups s'applique,
    /// et les gains qu'elle annule ne valent qu'un peu plus qu'une nulle.
    /// Renvoie les coups classés du meilleur au moins bon, et vrai si les
    /// distances ont servi ; `None` si la position n'est pas couverte.
    pub fn rank_root_moves(
        &self,
        board: &mut Board,
        moves: &[Move],
        rule50: bool,
    ) -> Option<(Vec<RankedMove>, bool)> {
        if !self.covers(board) || moves.is_empty() {
            return None;
        }
        let (mut ranked, dtz) = match self.rank_by_dtz(board, moves) {
            Some(ranked) => (ranked, true),
            None => (self.rank_by_wdl(board, moves, rule50)?, false),
        };
        ranked.sort_by_key(|ranked| -ranked.rank);
        Some((ranked, dtz))
    }

    fn rank_by_dtz(&self, board: &mut Board, moves: &[Move]) -> Option<Vec<RankedMove>> {
        let cnt50 = board.halfmove_clock() as i32;
        let repeated = board.has_repeated();
        let mut ranked = Vec::with_capacity(moves.len());
        for &mv in moves {
            board.make_move(mv);
            let dtz = if board.halfmove_clock() == 0 {
                // Coup qui remet le compteur à zéro : seul le résultat compte.
                self.search(board, false)
                    .map(|(value, _)| dtz_before_zeroing(-value))
            } else if board.halfmove_clock() >= 100 || board.is_repetition() {
                Some(0)
            } else {
                self.dtz(board).map(|dtz| -dtz + (-dtz).signum())
            };
            let mate = board.in_check() && board.legal_moves().is_empty();
            board.unmake_move(mv);
            let mut dtz = dtz?;
            if mate && dtz == 2 {
                dtz = 1;
            }
            // Un gain sûr : la distance tient dans les 50 coups et aucune
            // répétition n'a eu lieu (sinon, on presse le pas).
            let rank = if dtz > 0 {
                if dtz + cnt50 <= 99 && !repeated {
                    MAX_DTZ
                } else {
                    MAX_DTZ / 2 - (dtz + cnt50)
                }
            } else if dtz < 0 {
                if -dtz * 2 + cnt50 < 100 {
                    -MAX_DTZ
                } else {
                    -MAX_DTZ / 2 + (-dtz + cnt50)
                }
            } else {
                0
            };
            ranked.push(RankedMove { mv, rank });
        }
        Some(ranked)
    }

    fn rank_by_wdl(
        &self,
        board: &mut Board,
        moves: &[Move],
        rule50: bool,
    ) -> Option<Vec<RankedMove>> {
        const WDL_TO_RANK: [i32; 5] = [-MAX_DTZ, -MAX_DTZ + 101, 0, MAX_DTZ - 101, MAX_DTZ];
        let mut ranked = Vec::with_capacity(moves.len());
        for &mv in moves {
            board.make_move(mv);
            let draw = (rule50 && board.halfmove_clock() >= 100) || board.is_repetition();
            let wdl = if draw {
                Some(0)
            } else {
                self.search(board, false).map(|(value, _)| -value)
            };
            board.unmake_move(mv);
            ranked.push(RankedMove {
                mv,
                rank: WDL_TO_RANK[(wdl? + 2) as usize],
            });
        }
        Some(ranked)
    }
}

/// Distance juste avant un coup qui remet le compteur à zéro, d'après le
/// résultat de la position.
fn dtz_before_zeroing(wdl: i32) -> i32 {
    match wdl {
        2 => 1,
        1 => 101,
        -1 => -101,
        -2 => -1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
