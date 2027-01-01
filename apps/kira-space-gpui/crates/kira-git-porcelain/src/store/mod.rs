//! One walk's commits as columns, and the page packer.

mod encode;

use std::collections::{BTreeMap, HashMap};

use kira_wire::porcelain::DecorationRef;

use crate::log::CommitRecord;
use crate::{Result, invalid};

pub use encode::encode_chunk_frame;

/// Each distinct string with a stable id in insertion order.
#[derive(Debug, Default)]
struct Interner {
    ids: HashMap<String, u32>,
    values: Vec<String>,
}

impl Interner {
    fn intern(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = self.values.len() as u32;
        self.ids.insert(text.to_owned(), id);
        self.values.push(text.to_owned());
        id
    }
}

/// Rows `from..to`, offsets rebased to 0 at `from`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackedChunk {
    pub from: u32,
    pub to: u32,
    pub sha_width_bytes: u8,
    pub shas: Vec<u8>,
    /// One more than the rows.
    pub parent_offsets: Vec<u32>,
    pub parent_shas: Vec<u8>,
    /// Four per row: author and committer name and email.
    pub identity_ids: Vec<u32>,
    /// Two per row: author, committer.
    pub times: Vec<u32>,
    pub subject_bytes: Vec<u8>,
    /// One more than the rows.
    pub subject_offsets: Vec<u32>,
    /// The first id this chunk defines; the receiver's dictionary must be that long.
    pub dictionary_base: u32,
    pub dictionary: Vec<String>,
    /// Chunk-relative row and its refs.
    pub decorations: Vec<(u32, Vec<DecorationRef>)>,
}

/// Commits in walk order. The first one fixes the id width: 20 bytes or 32.
#[derive(Debug)]
pub struct Store {
    sha_width: usize,
    shas: Vec<u8>,
    parent_offsets: Vec<u32>,
    parent_shas: Vec<u8>,
    identity_ids: Vec<[u32; 4]>,
    times: Vec<[u32; 2]>,
    subjects: Vec<u8>,
    subject_offsets: Vec<u32>,
    decorations: BTreeMap<usize, Vec<DecorationRef>>,
    interner: Interner,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            sha_width: 0,
            shas: Vec::new(),
            parent_offsets: vec![0],
            parent_shas: Vec::new(),
            identity_ids: Vec::new(),
            times: Vec::new(),
            subjects: Vec::new(),
            subject_offsets: vec![0],
            decorations: BTreeMap::new(),
            interner: Interner::default(),
        }
    }
}

/// The wire's column is unsigned 32 bits: a date outside it is not worth a wider one.
fn clamp_time(seconds: i64) -> u32 {
    seconds.clamp(0, i64::from(u32::MAX)) as u32
}

fn push_id(column: &mut Vec<u8>, id: &str, width: usize) -> Result<()> {
    let start = column.len();
    column.resize(start + width, 0);
    hex::decode_to_slice(id, &mut column[start..])
        .map_err(|e| invalid!("gitstore: malformed sha {id}: {e}"))
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the next row. A malformed id leaves the store as it was.
    pub fn append(&mut self, record: &CommitRecord) -> Result<()> {
        let width = if self.sha_width == 0 {
            record.sha.len() / 2
        } else {
            self.sha_width
        };
        if width != 20 && width != 32 {
            return Err(invalid!("gitstore: malformed sha {}", record.sha));
        }
        let mut sha = Vec::with_capacity(width);
        push_id(&mut sha, &record.sha, width)?;
        let mut parents = Vec::with_capacity(record.parents.len() * width);
        for parent in &record.parents {
            push_id(&mut parents, parent, width)?;
        }

        self.sha_width = width;
        let row = self.row_count();
        self.shas.extend(sha);
        self.parent_shas.extend(parents);
        let before = self.parent_offsets.last().copied().unwrap_or(0);
        self.parent_offsets
            .push(before + record.parents.len() as u32);
        let (author, committer) = (&record.author, &record.committer);
        self.identity_ids.push(
            [
                &author.name,
                &author.email,
                &committer.name,
                &committer.email,
            ]
            .map(|text| self.interner.intern(text)),
        );
        self.times
            .push([author.timestamp, committer.timestamp].map(clamp_time));
        self.subjects.extend_from_slice(record.subject.as_bytes());
        self.subject_offsets.push(self.subjects.len() as u32);
        if !record.decoration.is_empty() {
            self.decorations.insert(row, record.decoration.clone());
        }
        Ok(())
    }

    pub fn row_count(&self) -> usize {
        self.identity_ids.len()
    }

    /// The number of distinct identity strings.
    pub fn dictionary_len(&self) -> usize {
        self.interner.values.len()
    }

    /// Empties the store; its walk starts again at row 0.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Packs rows `from..to` with the strings interned since `dictionary_base`. Panics on rows the
    /// store lacks.
    pub fn pack_slice(&self, from: usize, to: usize, dictionary_base: usize) -> PackedChunk {
        let width = self.sha_width;
        let parent_base = self.parent_offsets[from];
        let parent_end = self.parent_offsets[to];
        let subject_base = self.subject_offsets[from];
        let rebased = |column: &[u32], base: u32| {
            column[from..=to]
                .iter()
                .map(|offset| offset - base)
                .collect()
        };
        PackedChunk {
            from: from as u32,
            to: to as u32,
            sha_width_bytes: width as u8,
            shas: self.shas[from * width..to * width].to_vec(),
            parent_offsets: rebased(&self.parent_offsets, parent_base),
            parent_shas: self.parent_shas
                [parent_base as usize * width..parent_end as usize * width]
                .to_vec(),
            identity_ids: self.identity_ids[from..to].concat(),
            times: self.times[from..to].concat(),
            subject_bytes: self.subjects[subject_base as usize..self.subject_offsets[to] as usize]
                .to_vec(),
            subject_offsets: rebased(&self.subject_offsets, subject_base),
            dictionary_base: dictionary_base as u32,
            dictionary: self
                .interner
                .values
                .get(dictionary_base..)
                .unwrap_or_default()
                .to_vec(),
            decorations: self
                .decorations
                .range(from..to)
                .map(|(&row, refs)| ((row - from) as u32, refs.clone()))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
