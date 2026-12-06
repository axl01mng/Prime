//! Un fichier de tables Syzygy (`.rtbw` pour le résultat, `.rtbz` pour la
//! distance) : lecture de l'en-tête, index d'une position, décompression de
//! la valeur stockée.
//!
//! Un fichier contient une sous-table par camp au trait (les tables de
//! distance n'en gardent qu'un) et, avec des pions, par colonne du pion de
//! tête (a à d). Chaque sous-table est compressée par blocs : un code de
//! Huffman canonique dont chaque symbole se développe, par « appariement
//! récursif », en une suite de valeurs.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use super::maps::{maps, off_diagonal};
use crate::bitboard::{squares, Bitboard};
use crate::board::Board;
use crate::types::{Color, Piece, PieceType};

/// Nombre maximal de pièces d'une table, rois compris.
pub(super) const MAX_PIECES: usize = 7;

/// Fichier de résultats (WDL) ou de distances (DTZ).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Wdl,
    Dtz,
}

const WDL_MAGIC: [u8; 4] = [0x71, 0xE8, 0x23, 0x5D];
const DTZ_MAGIC: [u8; 4] = [0xD7, 0x66, 0x0C, 0xA5];

// Drapeaux d'une sous-table : les cinq premiers ne concernent que les tables
// de distance.
/// Camp au trait de la sous-table (1 : noirs).
const FLAG_STM: u8 = 1;
/// Les distances passent par une table de correspondance.
const FLAG_MAPPED: u8 = 2;
/// Distances des gains en demi-coups (sinon en coups).
const FLAG_WIN_PLIES: u8 = 4;
/// Distances des pertes en demi-coups (sinon en coups).
const FLAG_LOSS_PLIES: u8 = 8;
/// Table de correspondance sur 16 bits (sinon 8).
const FLAG_WIDE: u8 = 16;
/// Toutes les positions ont la même valeur.
const FLAG_SINGLE_VALUE: u8 = 128;

/// Les fichiers jusqu'à cette taille (toutes les tables à 5 pièces) sont lus
/// en entier à leur première consultation. Pour les plus gros, seul l'en-tête
/// est gardé en mémoire, et chaque consultation lit son bloc dans le fichier.
const MEMORY_LIMIT: u64 = 64 << 20;

/// Nombre de symboles d'un code.
const SYMBOLS: usize = 4096;

/// Ce que le nom d'une table dit de son matériel.
#[derive(Clone, Debug)]
pub(super) struct TableInfo {
    pub piece_count: usize,
    pub has_pawns: bool,
    /// Au moins une pièce autre qu'un roi est seule de son type et de sa
    /// couleur : elle se range avec les deux rois dans le premier groupe.
    pub has_unique_pieces: bool,
    /// Pions du camp de tête (le camp qui en a le moins, s'il en a), puis de
    /// l'autre camp.
    pub pawn_count: [usize; 2],
    /// Les deux camps ont le même matériel (KRvKR) : seuls les blancs au
    /// trait sont stockés.
    pub symmetric: bool,
}

/// Pourquoi une consultation échoue.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProbeError {
    /// Table de distance qui ne stocke que l'autre camp au trait.
    ChangeStm,
    /// Fichier abîmé, ou lecture impossible.
    Broken,
}

/// Une sous-table : groupes de pièces et données de décompression.
#[derive(Clone, Default)]
struct PairsData {
    flags: u8,
    /// Ordre des pièces dans l'index (codes de pièce du fichier).
    pieces: [u8; MAX_PIECES],
    /// Taille de chaque groupe de pièces, terminée par 0.
    group_len: [usize; MAX_PIECES + 1],
    /// Multiplicateur de chaque groupe dans l'index ; le dernier élément est
    /// le nombre de positions de la sous-table.
    group_idx: [u64; MAX_PIECES + 1],
    max_sym_len: u8,
    /// Longueur minimale d'un symbole, ou la valeur unique de la sous-table.
    min_sym_len: u8,
    blocks_num: u32,
    block_size: u64,
    /// Une entrée de l'index clairsemé toutes les `span` valeurs.
    span: u64,
    sparse_index_size: u64,
    /// Taille du tableau des longueurs de blocs, plus grand que le nombre de
    /// blocs pour que l'index clairsemé n'en sorte jamais.
    block_length_size: u32,
    /// Plus petit symbole de chaque longueur.
    lowest_sym: Vec<u16>,
    /// Plus petit code de chaque longueur, aligné à gauche sur 64 bits.
    base64: Vec<u64>,
    /// Symboles gauche et droit de chaque symbole (0xFFF à droite : feuille,
    /// dont la valeur est à gauche).
    btree: Vec<(u16, u16)>,
    /// Nombre de valeurs (moins une) que représente chaque symbole.
    symlen: Vec<u8>,
    /// Positions dans le fichier : index clairsemé (entrées de 6 octets),
    /// longueurs de blocs (16 bits), données compressées.
    sparse_index: usize,
    block_length: usize,
    data: u64,
    data_end: u64,
    /// Tables de distance : début de la correspondance de chaque résultat
    /// (gain, perte, gain annulé par les 50 coups, perte sauvée par les 50
    /// coups), relatif au début de la zone des correspondances.
    map_idx: [usize; 4],
}

/// Un fichier ouvert et son en-tête décodé.
pub(super) struct TableFile {
    kind: Kind,
    /// Tout le fichier, ou son en-tête quand `file` est présent.
    bytes: Vec<u8>,
    /// Fichier où lire les blocs compressés, quand ils ne sont pas en mémoire.
    file: Option<File>,
    /// Sous-tables par camp au trait (2 ou 1).
    sides: usize,
    subtables: Vec<PairsData>,
    /// Début de la zone des correspondances (tables de distance).
    map: usize,
}

/// `q` arrondi au multiple de 64 supérieur.
fn align64(q: u64) -> u64 {
    (q + 63) & !63
}

/// Lecture d'un octet, d'un entier sur 16 ou 32 bits (petit-boutiste).
fn byte(bytes: &[u8], at: usize) -> Result<u8, ProbeError> {
    bytes.get(at).copied().ok_or(ProbeError::Broken)
}

fn le16(bytes: &[u8], at: usize) -> Result<u16, ProbeError> {
    let b = bytes.get(at..at + 2).ok_or(ProbeError::Broken)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn le32(bytes: &[u8], at: usize) -> Result<u32, ProbeError> {
    let b = bytes.get(at..at + 4).ok_or(ProbeError::Broken)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Lit `buf.len()` octets du fichier à partir de `offset`.
#[cfg(unix)]
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.read_exact_at(buf, offset)
}

/// Lit `buf.len()` octets du fichier à partir de `offset`.
#[cfg(windows)]
fn read_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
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
fn read_at(_file: &File, _buf: &mut [u8], _offset: u64) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Code d'une pièce dans les fichiers : 1 à 6 pour les blancs (pion à roi),
/// 9 à 14 pour les noirs.
fn piece_code(piece: Piece) -> u8 {
    piece.kind as u8 + 1 + if piece.color == Color::Black { 8 } else { 0 }
}

impl TableFile {
    /// Ouvre un fichier et décode son en-tête. Le fichier doit correspondre au
    /// matériel `info`.
    pub(super) fn open(path: &Path, kind: Kind, info: &TableInfo) -> Result<TableFile, String> {
        let describe = |err: &dyn std::fmt::Display| format!("{}: {err}", path.display());
        let mut file = File::open(path).map_err(|err| describe(&err))?;
        let len = file.metadata().map_err(|err| describe(&err))?.len();
        if len % 64 != 16 {
            return Err(describe(&"unexpected file size"));
        }
        let mut table = TableFile {
            kind,
            bytes: Vec::new(),
            file: None,
            sides: 1,
            subtables: Vec::new(),
            map: 0,
        };
        if len <= MEMORY_LIMIT {
            file.read_to_end(&mut table.bytes)
                .map_err(|err| describe(&err))?;
            table
                .parse(info, len)
                .map_err(|_| describe(&"corrupted table"))?;
            return Ok(table);
        }
        // Gros fichier : l'en-tête d'abord (sa structure tient en général
        // dans le premier mégaoctet), puis tout ce qui précède les données.
        let mut prefix = 1 << 20;
        let header_len = loop {
            let n = prefix.min(len);
            table.bytes = vec![0; n as usize];
            read_at(&file, &mut table.bytes, 0).map_err(|err| describe(&err))?;
            match table.parse(info, len) {
                Ok(header_len) => break header_len,
                Err(_) if n < len => prefix *= 4,
                Err(_) => return Err(describe(&"corrupted table")),
            }
        };
        table.bytes = vec![0; header_len];
        read_at(&file, &mut table.bytes, 0).map_err(|err| describe(&err))?;
        table.file = Some(file);
        Ok(table)
    }

    /// Sous-table du camp au trait `side` (0 : blancs) et de la colonne
    /// `file` du pion de tête (0 sans pions).
    fn subtable(&self, side: usize, file: usize) -> &PairsData {
        &self.subtables[file * self.sides + side % self.sides]
    }

    /// Décode l'en-tête ; renvoie la longueur de tout ce qui précède les
    /// données compressées. Une erreur vient d'un fichier abîmé, ou d'un
    /// début de fichier trop court pour la structure de l'en-tête.
    #[allow(clippy::needless_range_loop)] // numéros de pièces, comme la référence
    fn parse(&mut self, info: &TableInfo, file_len: u64) -> Result<usize, ProbeError> {
        let bytes = &self.bytes;
        let magic = match self.kind {
            Kind::Wdl => WDL_MAGIC,
            Kind::Dtz => DTZ_MAGIC,
        };
        if bytes.get(..4) != Some(&magic[..]) {
            return Err(ProbeError::Broken);
        }
        let flags = byte(bytes, 4)?;
        if info.has_pawns != (flags & 2 != 0) || info.symmetric == (flags & 1 != 0) {
            return Err(ProbeError::Broken);
        }
        let mut p = 5;
        let sides = if self.kind == Kind::Wdl && !info.symmetric {
            2
        } else {
            1
        };
        let files = if info.has_pawns { 4 } else { 1 };
        // Des pions des deux côtés : les pions de l'autre camp forment le
        // deuxième groupe.
        let pp = info.has_pawns && info.pawn_count[1] > 0;
        let mut subtables = vec![PairsData::default(); sides * files];

        for f in 0..files {
            let order_byte = byte(bytes, p)?;
            let pp_byte = if pp { byte(bytes, p + 1)? } else { 0xFF };
            let order = [
                [order_byte & 0xF, pp_byte & 0xF],
                [order_byte >> 4, pp_byte >> 4],
            ];
            p += 1 + usize::from(pp);
            for k in 0..info.piece_count {
                let code = byte(bytes, p + k)?;
                for side in 0..sides {
                    subtables[f * sides + side].pieces[k] =
                        if side == 1 { code >> 4 } else { code & 0xF };
                }
            }
            p += info.piece_count;
            for side in 0..sides {
                set_groups(info, &mut subtables[f * sides + side], order[side], f)?;
            }
        }
        p += p & 1;

        for d in subtables.iter_mut() {
            p = set_sizes(d, bytes, p)?;
        }

        // Tables de distance : correspondances entre les valeurs stockées et
        // les distances.
        let map = p;
        if self.kind == Kind::Dtz {
            for f in 0..files {
                let d = &mut subtables[f * sides];
                if d.flags & FLAG_MAPPED == 0 {
                    continue;
                }
                if d.flags & FLAG_WIDE != 0 {
                    p += p & 1;
                    for i in 0..4 {
                        d.map_idx[i] = (p - map) / 2 + 1;
                        p += 2 * usize::from(le16(bytes, p)?) + 2;
                    }
                } else {
                    for i in 0..4 {
                        d.map_idx[i] = p - map + 1;
                        p += usize::from(byte(bytes, p)?) + 1;
                    }
                }
            }
            p += p & 1;
        }
        if p > bytes.len() {
            return Err(ProbeError::Broken);
        }

        // Index clairsemés, longueurs des blocs, puis les données, chaque
        // sous-table alignée sur 64 octets.
        let mut q = p as u64;
        for d in subtables.iter_mut() {
            d.sparse_index = q as usize;
            q += d.sparse_index_size * 6;
        }
        for d in subtables.iter_mut() {
            d.block_length = q as usize;
            q += u64::from(d.block_length_size) * 2;
        }
        let header_len = align64(q);
        for d in subtables.iter_mut() {
            q = align64(q);
            d.data = q;
            q += u64::from(d.blocks_num) * d.block_size;
            d.data_end = q;
        }
        if q > file_len {
            return Err(ProbeError::Broken);
        }

        self.sides = sides;
        self.subtables = subtables;
        self.map = map;
        Ok(header_len as usize)
    }

    /// Valeur stockée pour `board`. `flip` échange les couleurs (et retourne
    /// l'échiquier) : la table est rangée du point de vue du camp le plus
    /// fort, ou des blancs au trait quand le matériel est symétrique.
    ///
    /// Table de résultats : de -2 (perte) à 2 (gain). Table de distances : la
    /// distance en demi-coups jusqu'au prochain coup qui remet à zéro le
    /// compteur des 50 coups, pour une position dont le résultat est `wdl`.
    pub(super) fn probe(
        &self,
        board: &Board,
        info: &TableInfo,
        flip: bool,
        wdl: i32,
    ) -> Result<i32, ProbeError> {
        let (side, file, idx) = self.encode(board, info, flip)?;
        let value = self.decompress(self.subtable(side, file), idx)?;
        match self.kind {
            Kind::Wdl => Ok(i32::from(value) - 2),
            Kind::Dtz => self.map_score(file, value, wdl),
        }
    }

    /// Index de la position dans sa sous-table : camp au trait, colonne du
    /// pion de tête et index.
    #[allow(clippy::needless_range_loop)] // numéros de pièces, comme la référence
    fn encode(
        &self,
        board: &Board,
        info: &TableInfo,
        flip: bool,
    ) -> Result<(usize, usize, u64), ProbeError> {
        let maps = maps();
        let flip_color = if flip { 8 } else { 0 };
        let flip_squares = if flip { 56 } else { 0 };
        let side = usize::from(flip) ^ board.side_to_move().index();

        let mut sq = [0usize; MAX_PIECES];
        let mut pieces = [0u8; MAX_PIECES];
        let mut size = 0;
        let mut lead_count = 0;
        let mut lead_pawns: Bitboard = 0;
        let mut file = 0;

        // Avec des pions, le pion de tête (le plus au bord, puis le plus bas)
        // choisit la sous-table.
        if info.has_pawns {
            let code = self.subtable(0, 0).pieces[0] ^ flip_color;
            let color = if code & 8 != 0 {
                Color::Black
            } else {
                Color::White
            };
            lead_pawns = board.colored_pieces(color, PieceType::Pawn);
            for s in squares(lead_pawns) {
                if size == MAX_PIECES {
                    return Err(ProbeError::Broken);
                }
                sq[size] = s.index() ^ flip_squares;
                size += 1;
            }
            lead_count = size;
            if lead_count == 0 {
                return Err(ProbeError::Broken);
            }
            let mut lead = 0;
            for i in 1..lead_count {
                if maps.pawns[sq[i]] > maps.pawns[sq[lead]] {
                    lead = i;
                }
            }
            sq.swap(0, lead);
            let f = sq[0] % 8;
            file = f.min(7 - f);
        }

        // Une table de distance ne stocke qu'un camp au trait.
        if self.kind == Kind::Dtz {
            let stored = usize::from(self.subtable(0, file).flags & FLAG_STM);
            if stored != side && !(info.symmetric && !info.has_pawns) {
                return Err(ProbeError::ChangeStm);
            }
        }

        for s in squares(board.occupied() ^ lead_pawns) {
            if size == MAX_PIECES {
                return Err(ProbeError::Broken);
            }
            let piece = board.piece_on(s).ok_or(ProbeError::Broken)?;
            sq[size] = s.index() ^ flip_squares;
            pieces[size] = piece_code(piece) ^ flip_color;
            size += 1;
        }
        if size != info.piece_count {
            return Err(ProbeError::Broken);
        }
        let d = self.subtable(side, file);

        // Les pièces dans l'ordre du fichier.
        for i in lead_count..size - 1 {
            for j in i + 1..size {
                if d.pieces[i] == pieces[j] {
                    pieces.swap(i, j);
                    sq.swap(i, j);
                    break;
                }
            }
        }

        // La première pièce dans les colonnes a à d.
        if sq[0] % 8 > 3 {
            for s in &mut sq[..size] {
                *s ^= 7;
            }
        }

        let mut idx = if info.has_pawns {
            let mut idx = maps.lead_pawn_idx[lead_count][sq[0]];
            sq[1..lead_count].sort_by_key(|&s| maps.pawns[s]);
            for i in 1..lead_count {
                idx += maps.binomial[i][maps.pawns[sq[i]]];
            }
            idx
        } else {
            // Sans pions, la première pièce dans les rangées 1 à 4, puis, de
            // la diagonale a1-h8, la première pièce du groupe de tête qui
            // n'est pas dessus en dessous.
            if sq[0] / 8 > 3 {
                for s in &mut sq[..size] {
                    *s ^= 56;
                }
            }
            for i in 0..d.group_len[0] {
                let off = off_diagonal(sq[i]);
                if off == 0 {
                    continue;
                }
                if off > 0 {
                    for s in &mut sq[i..size] {
                        *s = ((*s >> 3) | (*s << 3)) & 63;
                    }
                }
                break;
            }
            if info.has_unique_pieces {
                let rank = |s: usize| s / 8;
                let adjust1 = usize::from(sq[1] > sq[0]);
                let adjust2 = usize::from(sq[2] > sq[0]) + usize::from(sq[2] > sq[1]);
                let idx = if off_diagonal(sq[0]) != 0 {
                    (maps.a1d1d4[sq[0]] * 63 + (sq[1] - adjust1)) * 62 + sq[2] - adjust2
                } else if off_diagonal(sq[1]) != 0 {
                    (6 * 63 + rank(sq[0]) * 28 + maps.b1h1h7[sq[1]]) * 62 + sq[2] - adjust2
                } else if off_diagonal(sq[2]) != 0 {
                    6 * 63 * 62
                        + 4 * 28 * 62
                        + rank(sq[0]) * 7 * 28
                        + (rank(sq[1]) - adjust1) * 28
                        + maps.b1h1h7[sq[2]]
                } else {
                    6 * 63 * 62
                        + 4 * 28 * 62
                        + 4 * 7 * 28
                        + rank(sq[0]) * 7 * 6
                        + (rank(sq[1]) - adjust1) * 6
                        + (rank(sq[2]) - adjust2)
                };
                idx as u64
            } else {
                maps.kk[maps.a1d1d4[sq[0]]][sq[1]] as u64
            }
        };

        // Les autres groupes, chacun compté par combinaisons des cases encore
        // libres.
        idx *= d.group_idx[0];
        let mut start = d.group_len[0];
        let mut remaining_pawns = info.has_pawns && info.pawn_count[1] > 0;
        let mut next = 1;
        while next <= MAX_PIECES && d.group_len[next] != 0 {
            let len = d.group_len[next];
            if start + len > size {
                return Err(ProbeError::Broken);
            }
            sq[start..start + len].sort_unstable();
            let mut n = 0;
            for i in 0..len {
                let s = sq[start + i];
                let adjust = sq[..start].iter().filter(|&&t| s > t).count();
                let pos = s
                    .checked_sub(adjust + if remaining_pawns { 8 } else { 0 })
                    .ok_or(ProbeError::Broken)?;
                n += maps.binomial[i + 1][pos];
            }
            remaining_pawns = false;
            idx += n * d.group_idx[next];
            start += len;
            next += 1;
        }
        Ok((side, file, idx))
    }

    /// Valeur d'index `idx` de la sous-table `d`.
    fn decompress(&self, d: &PairsData, idx: u64) -> Result<u16, ProbeError> {
        if d.flags & FLAG_SINGLE_VALUE != 0 {
            return Ok(u16::from(d.min_sym_len));
        }

        // L'index clairsemé donne, toutes les `span` valeurs, un bloc et une
        // position dans ce bloc ; on avance ou recule de bloc en bloc jusqu'à
        // celui qui contient la valeur.
        let k = idx / d.span;
        if k >= d.sparse_index_size || d.block_length_size == 0 {
            return Err(ProbeError::Broken);
        }
        let entry = d.sparse_index + 6 * k as usize;
        let mut block = le32(&self.bytes, entry)? as usize;
        let mut offset = i64::from(le16(&self.bytes, entry + 4)?);
        offset += (idx % d.span) as i64 - (d.span / 2) as i64;
        let block_count = d.block_length_size as usize;
        if block >= block_count {
            block = block_count - 1;
        }
        let block_length = |i: usize| le16(&self.bytes, d.block_length + 2 * i).map(i64::from);
        while offset < 0 && block > 0 {
            block -= 1;
            offset += block_length(block)? + 1;
        }
        while offset > block_length(block)? && block + 1 < block_count {
            offset -= block_length(block)? + 1;
            block += 1;
        }

        // Le bloc, et 8 octets de plus : la lecture des symboles prend
        // toujours un peu d'avance.
        let start = d.data + block as u64 * d.block_size;
        if start >= d.data_end {
            return Err(ProbeError::Broken);
        }
        let len = (d.block_size + 8).min(d.data_end - start) as usize;
        let mut buffer = Vec::new();
        let bytes: &[u8] = match &self.file {
            None => self
                .bytes
                .get(start as usize..start as usize + len)
                .ok_or(ProbeError::Broken)?,
            Some(file) => {
                buffer.resize(len, 0);
                read_at(file, &mut buffer, start).map_err(|_| ProbeError::Broken)?;
                &buffer
            }
        };
        let be32 = |at: usize| {
            bytes
                .get(at..at + 4)
                .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };

        // Lecture des symboles : chacun représente `symlen + 1` valeurs.
        let mut buf64 = (u64::from(be32(0)) << 32) | u64::from(be32(4));
        let mut pos = 8;
        // Bits valides dans `buf64` : toujours plus de 32 en début de tour.
        let mut buf64_size = 64;
        let min_sym_len = usize::from(d.min_sym_len);
        let mut sym;
        loop {
            // Longueur du symbole : les codes les plus longs sont les plus
            // petits.
            let mut len = 0;
            while buf64 < d.base64[len] {
                len += 1;
            }
            sym = ((buf64 - d.base64[len]) >> (64 - len - min_sym_len)) as u16;
            sym = sym.wrapping_add(d.lowest_sym[len]) & (SYMBOLS as u16 - 1);
            let count = i64::from(d.symlen[usize::from(sym)]) + 1;
            if offset < count {
                break;
            }
            offset -= count;
            let bits = len + min_sym_len;
            if bits > buf64_size {
                return Err(ProbeError::Broken);
            }
            buf64 <<= bits;
            buf64_size -= bits;
            if buf64_size <= 32 {
                buf64_size += 32;
                buf64 |= u64::from(be32(pos)) << (64 - buf64_size);
                pos += 4;
            }
        }

        // Le symbole se développe en deux symboles, récursivement, jusqu'à la
        // valeur cherchée.
        while d.symlen[usize::from(sym)] != 0 {
            let (left, right) = d.btree[usize::from(sym)];
            let count = i64::from(d.symlen[usize::from(left)]) + 1;
            if offset < count {
                sym = left;
            } else {
                offset -= count;
                sym = right;
            }
        }
        Ok(d.btree[usize::from(sym)].0)
    }

    /// Distance en demi-coups correspondant à la valeur stockée `value`,
    /// pour une position de résultat `wdl`.
    fn map_score(&self, file: usize, value: u16, wdl: i32) -> Result<i32, ProbeError> {
        // Index de `map_idx` selon le résultat : perte, perte sauvée, nulle,
        // gain annulé, gain.
        const WDL_MAP: [usize; 5] = [1, 3, 0, 2, 0];
        let d = self.subtable(0, file);
        let mut value = i32::from(value);
        if d.flags & FLAG_MAPPED != 0 {
            let idx = d.map_idx[WDL_MAP[(wdl + 2) as usize]] + value as usize;
            value = if d.flags & FLAG_WIDE != 0 {
                i32::from(le16(&self.bytes, self.map + 2 * idx)?)
            } else {
                i32::from(byte(&self.bytes, self.map + idx)?)
            };
        }
        // Distances stockées en coups : on les ramène en demi-coups.
        if (wdl == 2 && d.flags & FLAG_WIN_PLIES == 0)
            || (wdl == -2 && d.flags & FLAG_LOSS_PLIES == 0)
            || wdl == 1
            || wdl == -1
        {
            value *= 2;
        }
        Ok(value + 1)
    }
}

/// Groupes de pièces d'une sous-table et multiplicateur de chacun dans
/// l'index. Un groupe réunit les pièces identiques (même type, même
/// couleur), sauf le premier : sans pions, les deux rois et une pièce
/// unique (ou les deux rois seuls) ; avec des pions, les pions de tête.
/// L'ordre des groupes dans l'index est propre à chaque sous-table.
fn set_groups(
    info: &TableInfo,
    d: &mut PairsData,
    order: [u8; 2],
    file: usize,
) -> Result<(), ProbeError> {
    let maps = maps();
    let mut n = 0;
    let mut first_len: i32 = if info.has_pawns {
        0
    } else if info.has_unique_pieces {
        3
    } else {
        2
    };
    d.group_len[0] = 1;
    for i in 1..info.piece_count {
        first_len -= 1;
        if first_len > 0 || d.pieces[i] == d.pieces[i - 1] {
            d.group_len[n] += 1;
        } else {
            n += 1;
            d.group_len[n] = 1;
        }
    }
    n += 1;
    d.group_len[n] = 0;

    // Groupes de 6 pièces identiques ou plus : hors de portée des tables.
    if d.group_len.iter().any(|&len| len >= maps.binomial.len()) {
        return Err(ProbeError::Broken);
    }

    let pp = info.has_pawns && info.pawn_count[1] > 0;
    let mut next = if pp { 2 } else { 1 };
    let mut free_squares = 64 - d.group_len[0] - if pp { d.group_len[1] } else { 0 };
    let mut idx: u64 = 1;
    let mut k = 0;
    while next < n || k == usize::from(order[0]) || k == usize::from(order[1]) {
        if k > 15 || next > n {
            return Err(ProbeError::Broken);
        }
        if k == usize::from(order[0]) {
            d.group_idx[0] = idx;
            idx *= if info.has_pawns {
                maps.lead_pawns_size[d.group_len[0]][file]
            } else if info.has_unique_pieces {
                31_332
            } else {
                462
            };
        } else if k == usize::from(order[1]) {
            d.group_idx[1] = idx;
            idx *= maps.binomial[d.group_len[1]][48 - d.group_len[0]];
        } else {
            if next >= n {
                return Err(ProbeError::Broken);
            }
            d.group_idx[next] = idx;
            idx *= maps.binomial[d.group_len[next]][free_squares];
            free_squares -= d.group_len[next];
            next += 1;
        }
        k += 1;
    }
    d.group_idx[n] = idx;
    Ok(())
}

/// Décode la description d'une sous-table (taille des blocs, code de
/// Huffman, arbre des symboles) à partir de `p` ; renvoie la position qui
/// suit.
fn set_sizes(d: &mut PairsData, bytes: &[u8], mut p: usize) -> Result<usize, ProbeError> {
    d.flags = byte(bytes, p)?;
    p += 1;
    if d.flags & FLAG_SINGLE_VALUE != 0 {
        d.min_sym_len = byte(bytes, p)?;
        return Ok(p + 1);
    }

    let groups = d
        .group_len
        .iter()
        .position(|&len| len == 0)
        .unwrap_or(MAX_PIECES);
    let tb_size = d.group_idx[groups];
    let block_size_log = byte(bytes, p)?;
    let span_log = byte(bytes, p + 1)?;
    if block_size_log >= 64 || span_log >= 64 {
        return Err(ProbeError::Broken);
    }
    d.block_size = 1 << block_size_log;
    d.span = 1 << span_log;
    d.sparse_index_size = (tb_size + d.span - 1) / d.span;
    let padding = byte(bytes, p + 2)?;
    d.blocks_num = le32(bytes, p + 3)?;
    d.block_length_size = d.blocks_num + u32::from(padding);
    d.max_sym_len = byte(bytes, p + 7)?;
    d.min_sym_len = byte(bytes, p + 8)?;
    p += 9;
    if d.min_sym_len == 0 || d.min_sym_len > d.max_sym_len || d.max_sym_len >= 64 {
        return Err(ProbeError::Broken);
    }

    // Code de Huffman canonique : les codes d'une même longueur sont des
    // entiers consécutifs, et les codes longs sont les plus petits.
    let lengths = usize::from(d.max_sym_len - d.min_sym_len) + 1;
    d.lowest_sym = (0..lengths)
        .map(|i| le16(bytes, p + 2 * i))
        .collect::<Result<_, _>>()?;
    d.base64 = vec![0; lengths];
    for i in (0..lengths - 1).rev() {
        d.base64[i] = d.base64[i + 1]
            .wrapping_add(u64::from(d.lowest_sym[i]))
            .wrapping_sub(u64::from(d.lowest_sym[i + 1]))
            / 2;
        if d.base64[i].wrapping_mul(2) < d.base64[i + 1] {
            return Err(ProbeError::Broken);
        }
    }
    for (i, base) in d.base64.iter_mut().enumerate() {
        *base <<= 64 - i - usize::from(d.min_sym_len);
    }
    p += 2 * lengths;

    // Arbre des symboles : 3 octets par symbole, 12 bits à gauche et 12 bits
    // à droite.
    let symbols = usize::from(le16(bytes, p)?);
    p += 2;
    if symbols > SYMBOLS {
        return Err(ProbeError::Broken);
    }
    let tree = bytes.get(p..p + 3 * symbols).ok_or(ProbeError::Broken)?;
    d.btree = vec![(0, 0xFFF); SYMBOLS];
    for (s, lr) in tree.chunks_exact(3).enumerate() {
        let left = (u16::from(lr[1] & 0xF) << 8) | u16::from(lr[0]);
        let right = (u16::from(lr[2]) << 4) | u16::from(lr[1] >> 4);
        d.btree[s] = (left, right);
    }
    d.symlen = vec![0; SYMBOLS];
    let mut state = vec![Visit::New; SYMBOLS];
    for s in 0..symbols {
        if state[s] == Visit::New {
            d.symlen[s] = set_symlen(d, s, &mut state)?;
        }
    }
    Ok(p + 3 * symbols + (symbols & 1))
}

/// État d'un symbole pendant le calcul de `symlen`.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Visit {
    New,
    InProgress,
    Done,
}

/// Nombre de valeurs (moins une) que représente le symbole `s` : 0 pour une
/// feuille, sinon la somme de ses deux symboles, plus un. Un arbre qui boucle
/// trahit un fichier abîmé.
fn set_symlen(d: &mut PairsData, s: usize, state: &mut [Visit]) -> Result<u8, ProbeError> {
    state[s] = Visit::InProgress;
    let (left, right) = d.btree[s];
    if right == 0xFFF {
        state[s] = Visit::Done;
        return Ok(0);
    }
    let (left, right) = (usize::from(left), usize::from(right));
    if state[left] == Visit::InProgress || state[right] == Visit::InProgress {
        return Err(ProbeError::Broken);
    }
    if state[left] == Visit::New {
        d.symlen[left] = set_symlen(d, left, state)?;
    }
    if state[right] == Visit::New {
        d.symlen[right] = set_symlen(d, right, state)?;
    }
    state[s] = Visit::Done;
    Ok((u32::from(d.symlen[left]) + u32::from(d.symlen[right]) + 1) as u8)
}
