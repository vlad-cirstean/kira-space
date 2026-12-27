//! The loaded commits of one graph: fixed-width shas, interned identities, flat parent columns.

use kira_core::text::short_sha;
use std::collections::{BTreeMap, HashMap};

use kira_wire::porcelain;

/// A ref or HEAD marker drawn on a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecorationRef {
    Branch { name: String, is_head: bool },
    RemoteBranch { name: String },
    Tag { name: String },
    Head,
    Stash { index: u32 },
}

impl DecorationRef {
    /// As `commit.detail` states it.
    pub fn from_wire(wire: &porcelain::DecorationRef) -> Option<Self> {
        let index = wire.index.to_string();
        let name = if wire.kind == porcelain::DecorationRefKind("stash".into()) {
            &index
        } else {
            &wire.name
        };
        crate::graph_stream::decoration(&wire.kind.0, Some(name), wire.is_head)
    }
}

/// A parent row not loaded yet.
pub const UNRESOLVED_PARENT: i32 = -1;

/// One packed page as it comes off the wire: little-endian columns, parent and identity ids
/// relative to this chunk and the store's interner.
#[derive(Clone, Debug, Default)]
pub struct PackedChunk {
    pub from: u32,
    pub to: u32,
    pub sha_width: usize,
    pub shas: Vec<u8>,
    pub parent_offsets: Vec<u32>,
    pub parent_shas: Vec<u8>,
    /// Author name, author email, committer name, committer email per row.
    pub identity_ids: Vec<u32>,
    /// Author and committer time per row.
    pub times: Vec<u32>,
    pub subject_bytes: Vec<u8>,
    pub subject_offsets: Vec<u32>,
    pub dictionary_base: u32,
    pub dictionary: Vec<String>,
    /// Keyed by row relative to `from`.
    pub decorations: Vec<(u32, Vec<DecorationRef>)>,
}

/// Why a chunk cannot follow what the store holds; the graph must reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkError {
    OutOfOrder,
    DictionaryGap,
    Malformed,
}

impl std::fmt::Display for ChunkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::OutOfOrder => "the commit chunk does not start at the next row",
            Self::DictionaryGap => "the commit chunk's dictionary does not follow the last one",
            Self::Malformed => "the commit chunk is malformed",
        })
    }
}

impl std::error::Error for ChunkError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appended {
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub timestamp: u32,
}

#[derive(Clone, Default)]
struct Interner {
    ids: HashMap<Box<str>, u32>,
    values: Vec<Box<str>>,
}

impl Interner {
    fn intern(&mut self, value: &str) -> u32 {
        if let Some(id) = self.ids.get(value) {
            return *id;
        }
        let id = self.values.len() as u32;
        self.ids.insert(value.into(), id);
        self.values.push(value.into());
        id
    }
}

type Sha = [u8; 32];

fn sha_key(bytes: &[u8]) -> Sha {
    let mut key = [0; 32];
    key[..bytes.len().min(32)].copy_from_slice(&bytes[..bytes.len().min(32)]);
    key
}

/// The bytes of a hex sha; `None` when it is not `width` bytes of hex.
pub fn hex_to_bytes(hex: &str, width: usize) -> Option<Vec<u8>> {
    if hex.len() != width * 2 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..width)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0xf)] as char);
    }
    out
}

/// A commit to append by value, for tests and fixtures.
#[derive(Clone, Debug, Default)]
pub struct CommitRecord {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: (String, String, u32),
    pub committer: (String, String, u32),
    pub subject: String,
    pub decoration: Vec<DecorationRef>,
}

#[derive(Clone)]
pub struct CommitStore {
    width: usize,
    shas: Vec<u8>,
    rows: HashMap<Sha, u32>,
    interner: Interner,
    identities: Vec<[u32; 4]>,
    times: Vec<[u32; 2]>,
    subjects: String,
    subject_offsets: Vec<u32>,
    parent_offsets: Vec<u32>,
    parent_rows: Vec<i32>,
    decorations: BTreeMap<u32, Vec<DecorationRef>>,
    /// Parent slots whose sha is not loaded yet.
    pending: BTreeMap<u32, Sha>,
    /// Slots resolved since the last [`CommitStore::take_resolved`].
    resolved: Vec<u32>,
}

impl Default for CommitStore {
    fn default() -> Self {
        Self {
            width: 0,
            shas: Vec::new(),
            rows: HashMap::new(),
            interner: Interner::default(),
            identities: Vec::new(),
            times: Vec::new(),
            subjects: String::new(),
            subject_offsets: vec![0],
            parent_offsets: vec![0],
            parent_rows: Vec::new(),
            decorations: BTreeMap::new(),
            pending: BTreeMap::new(),
            resolved: Vec::new(),
        }
    }
}

impl CommitStore {
    pub fn len(&self) -> u32 {
        self.identities.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.identities.is_empty()
    }

    /// Bytes per sha; 20 before the first commit.
    pub fn sha_width(&self) -> usize {
        if self.width == 0 { 20 } else { self.width }
    }

    /// Makes room for `rows` more rows. A copy holds exactly its rows, so the first append into
    /// one would move them all.
    pub fn reserve(&mut self, rows: u32) {
        let rows = rows as usize;
        let subject = self.subjects.len() / self.identities.len().max(1);
        self.shas.reserve(rows * self.sha_width());
        self.rows.reserve(rows);
        self.identities.reserve(rows);
        self.times.reserve(rows);
        self.subjects.reserve(rows * subject);
        self.subject_offsets.reserve(rows);
        self.parent_offsets.reserve(rows);
        self.parent_rows.reserve(rows);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn sha_bytes(&self, row: u32) -> &[u8] {
        let start = row as usize * self.width;
        &self.shas[start..start + self.width]
    }

    pub fn sha(&self, row: u32) -> String {
        bytes_to_hex(self.sha_bytes(row))
    }

    pub fn short_sha(&self, row: u32) -> String {
        short_sha(&self.sha(row)).to_owned()
    }

    pub fn row_of_sha(&self, hex: &str) -> Option<u32> {
        if self.width == 0 {
            return None;
        }
        let bytes = hex_to_bytes(hex, self.width)?;
        self.rows.get(&sha_key(&bytes)).copied()
    }

    pub fn subject(&self, row: u32) -> &str {
        let start = self.subject_offsets[row as usize] as usize;
        let end = self.subject_offsets[row as usize + 1] as usize;
        &self.subjects[start..end]
    }

    pub fn strings(&self) -> impl ExactSizeIterator<Item = &str> {
        self.interner.values.iter().map(AsRef::as_ref)
    }

    /// Author name, author email, committer name, committer email, as interned ids.
    pub fn identity_ids(&self, row: u32) -> [u32; 4] {
        self.identities[row as usize]
    }

    fn identity(&self, name: u32, email: u32, timestamp: u32) -> Identity<'_> {
        Identity {
            name: &self.interner.values[name as usize],
            email: &self.interner.values[email as usize],
            timestamp,
        }
    }

    pub fn author(&self, row: u32) -> Identity<'_> {
        let [name, email, ..] = self.identities[row as usize];
        self.identity(name, email, self.times[row as usize][0])
    }

    pub fn committer(&self, row: u32) -> Identity<'_> {
        let [_, _, name, email] = self.identities[row as usize];
        self.identity(name, email, self.times[row as usize][1])
    }

    /// Parent rows of `row`; [`UNRESOLVED_PARENT`] where the parent is not loaded.
    pub fn parents(&self, row: u32) -> &[i32] {
        let start = self.parent_offsets[row as usize] as usize;
        let end = self.parent_offsets[row as usize + 1] as usize;
        &self.parent_rows[start..end]
    }

    pub fn parent_sha(&self, row: u32, index: usize) -> Option<String> {
        let parent = *self.parents(row).get(index)?;
        if parent != UNRESOLVED_PARENT {
            return Some(self.sha(parent as u32));
        }
        let slot = self.parent_offsets[row as usize] + index as u32;
        self.pending
            .get(&slot)
            .map(|sha| bytes_to_hex(&sha[..self.width]))
    }

    pub fn parent_shas(&self, row: u32) -> Vec<String> {
        (0..self.parents(row).len())
            .filter_map(|i| self.parent_sha(row, i))
            .collect()
    }

    pub fn decorations(&self, row: u32) -> &[DecorationRef] {
        self.decorations.get(&row).map_or(&[], Vec::as_slice)
    }

    /// The rows that carry a ref, ascending.
    pub fn decorated_rows(&self) -> impl Iterator<Item = u32> + '_ {
        self.decorations
            .iter()
            .filter(|(_, refs)| !refs.is_empty())
            .map(|(&row, _)| row)
    }

    /// The row of the newest commit carrying branch `name`, local or on a remote.
    pub fn row_of_branch_tip(&self, name: &str) -> Option<u32> {
        let suffix = format!("/{name}");
        self.decorations
            .iter()
            .find(|(_, refs)| {
                refs.iter().any(|r| match r {
                    DecorationRef::Branch { name: n, .. } => n == name,
                    DecorationRef::RemoteBranch { name: n } => n.ends_with(&suffix),
                    _ => false,
                })
            })
            .map(|(row, _)| *row)
    }

    pub fn parent_offsets(&self) -> &[u32] {
        &self.parent_offsets
    }

    pub fn parent_rows(&self) -> &[i32] {
        &self.parent_rows
    }

    /// The parent slots that became loaded since the last call: the layout's input.
    pub fn take_resolved(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.resolved)
    }

    fn set_width(&mut self, width: usize) -> Result<(), ChunkError> {
        if self.width == 0 && matches!(width, 20 | 32) {
            self.width = width;
        }
        (self.width == width)
            .then_some(())
            .ok_or(ChunkError::Malformed)
    }

    fn push_row(&mut self, sha: &[u8], subject: &str, ids: [u32; 4], times: [u32; 2]) {
        let row = self.len();
        self.shas.extend_from_slice(sha);
        self.rows.insert(sha_key(sha), row);
        self.identities.push(ids);
        self.times.push(times);
        self.subjects.push_str(subject);
        self.subject_offsets.push(self.subjects.len() as u32);
    }

    fn push_parent(&mut self, sha: &[u8]) {
        let key = sha_key(sha);
        match self.rows.get(&key) {
            Some(row) => self.parent_rows.push(*row as i32),
            None => {
                self.pending.insert(self.parent_rows.len() as u32, key);
                self.parent_rows.push(UNRESOLVED_PARENT);
            }
        }
    }

    fn resolve_pending(&mut self) {
        let rows = &self.rows;
        let parent_rows = &mut self.parent_rows;
        let resolved = &mut self.resolved;
        self.pending.retain(|slot, sha| match rows.get(sha) {
            Some(row) => {
                parent_rows[*slot as usize] = *row as i32;
                resolved.push(*slot);
                false
            }
            None => true,
        });
    }

    /// Appends a wire page; on an error the store is unchanged.
    pub fn append_packed(&mut self, chunk: &PackedChunk) -> Result<Appended, ChunkError> {
        let from = self.len();
        if chunk.from != from {
            return Err(ChunkError::OutOfOrder);
        }
        if chunk.dictionary_base as usize != self.interner.values.len() {
            return Err(ChunkError::DictionaryGap);
        }
        let count = (chunk.to.saturating_sub(chunk.from)) as usize;
        let width = chunk.sha_width;
        let strings = self.interner.values.len() + chunk.dictionary.len();
        let sized = chunk.shas.len() == count * width
            && chunk.identity_ids.len() == count * 4
            && chunk.times.len() == count * 2
            && chunk.subject_offsets.len() == count + 1
            && chunk.parent_offsets.len() == count + 1
            && chunk.subject_offsets.windows(2).all(|w| w[0] <= w[1])
            && chunk.parent_offsets.windows(2).all(|w| w[0] <= w[1])
            && chunk.subject_offsets[count] as usize <= chunk.subject_bytes.len()
            && chunk.parent_offsets[count] as usize * width <= chunk.parent_shas.len()
            && chunk.identity_ids.iter().all(|id| (*id as usize) < strings);
        if !sized {
            return Err(ChunkError::Malformed);
        }
        if count > 0 {
            self.set_width(width)?;
        }
        for value in &chunk.dictionary {
            self.interner.intern(value);
        }
        let mut decorations: HashMap<u32, &Vec<DecorationRef>> = chunk
            .decorations
            .iter()
            .map(|(row, refs)| (*row, refs))
            .collect();
        for i in 0..count {
            let start = chunk.subject_offsets[i] as usize;
            let end = chunk.subject_offsets[i + 1] as usize;
            let ids = &chunk.identity_ids[i * 4..i * 4 + 4];
            self.push_row(
                &chunk.shas[i * width..(i + 1) * width],
                &String::from_utf8_lossy(&chunk.subject_bytes[start..end]),
                [ids[0], ids[1], ids[2], ids[3]],
                [chunk.times[i * 2], chunk.times[i * 2 + 1]],
            );
            if let Some(refs) = decorations.remove(&(i as u32))
                && !refs.is_empty()
            {
                self.decorations.insert(from + i as u32, refs.clone());
            }
            for p in chunk.parent_offsets[i]..chunk.parent_offsets[i + 1] {
                let p = p as usize;
                self.push_parent(&chunk.parent_shas[p * width..(p + 1) * width]);
            }
            self.parent_offsets.push(self.parent_rows.len() as u32);
        }
        self.resolve_pending();
        Ok(Appended {
            from,
            to: self.len(),
        })
    }

    /// Appends by value. A record whose sha is not hex of the store's width is dropped.
    pub fn append_records(&mut self, records: &[CommitRecord]) -> Appended {
        let from = self.len();
        for record in records {
            let width = record.sha.len() / 2;
            let Some(sha) = hex_to_bytes(&record.sha, width) else {
                continue;
            };
            if self.set_width(width).is_err() {
                continue;
            }
            let row = self.len();
            let ids = [
                self.interner.intern(&record.author.0),
                self.interner.intern(&record.author.1),
                self.interner.intern(&record.committer.0),
                self.interner.intern(&record.committer.1),
            ];
            self.push_row(
                &sha,
                &record.subject,
                ids,
                [record.author.2, record.committer.2],
            );
            if !record.decoration.is_empty() {
                self.decorations.insert(row, record.decoration.clone());
            }
            for parent in &record.parents {
                if let Some(parent) = hex_to_bytes(parent, width) {
                    self.push_parent(&parent);
                }
            }
            self.parent_offsets.push(self.parent_rows.len() as u32);
        }
        self.resolve_pending();
        Appended {
            from,
            to: self.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(n: u32) -> String {
        format!("{n:08x}{}", "0".repeat(32))
    }

    fn record(n: u32, parents: &[u32]) -> CommitRecord {
        CommitRecord {
            sha: sha(n),
            parents: parents.iter().map(|p| sha(*p)).collect(),
            author: ("a".into(), "a@x".into(), 1),
            committer: ("a".into(), "a@x".into(), 1),
            subject: format!("commit {n}"),
            decoration: Vec::new(),
        }
    }

    /// A parent loaded by a later page resolves its slot once and is reported to the layout.
    #[test]
    fn a_later_page_resolves_the_parent_slot() {
        let mut store = CommitStore::default();
        store.append_records(&[record(1, &[2])]);
        assert_eq!(store.parents(0), [UNRESOLVED_PARENT]);
        assert_eq!(store.parent_shas(0), [sha(2)]);
        assert!(store.take_resolved().is_empty());

        store.append_records(&[record(2, &[])]);
        assert_eq!(store.parents(0), [1]);
        assert_eq!(store.take_resolved(), [0]);
        assert!(store.take_resolved().is_empty());
        assert_eq!(store.row_of_sha(&sha(2)), Some(1));
        assert_eq!(store.row_of_sha(&sha(9)), None);
    }

    #[test]
    fn a_page_out_of_order_or_past_the_dictionary_changes_nothing() {
        let mut store = CommitStore::default();
        store.append_records(&[record(1, &[])]);
        let late = PackedChunk {
            from: 5,
            to: 5,
            ..PackedChunk::default()
        };
        assert_eq!(store.append_packed(&late), Err(ChunkError::OutOfOrder));
        let gap = PackedChunk {
            from: 1,
            to: 1,
            dictionary_base: 9,
            ..PackedChunk::default()
        };
        assert_eq!(store.append_packed(&gap), Err(ChunkError::DictionaryGap));
        assert_eq!(store.len(), 1);
    }
}
