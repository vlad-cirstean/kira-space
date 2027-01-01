//! Keeps everything the desktop applied for one session, across reconnects. Tests assert on it:
//! order, repeats, hooks, exit.

use crate::scenario::subsequence_miss;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_runner_client::{BoxError, Handler};
use kira_runner_journal::{Gap, Kind, decode_gap};
use kira_runner_proto::message::Record;
use kira_runner_proto::payload::{self, ExitPayload, HookPayload, LinePayload};

/// One applied record, decoded.
#[derive(Clone, Debug)]
pub struct Entry {
    pub seq: u64,
    pub kind: Kind,
    /// Output bytes, line text or hook body.
    pub text: Vec<u8>,
    pub exit: Option<ExitPayload>,
    pub gap: Option<Gap>,
}

impl Entry {
    fn decode(record: &Record) -> Result<Self, BoxError> {
        let kinds = [
            Kind::Output,
            Kind::Line,
            Kind::Hook,
            Kind::Exit,
            Kind::Gap,
            Kind::Meta,
        ];
        let kind = kinds
            .into_iter()
            .find(|kind| *kind as u8 == record.kind)
            .ok_or_else(|| format!("seq {}: unknown kind {}", record.seq, record.kind))?;
        let mut entry = Self {
            seq: record.seq,
            kind,
            text: Vec::new(),
            exit: None,
            gap: None,
        };
        match kind {
            Kind::Output => entry.text.clone_from(&record.payload),
            Kind::Line => entry.text = payload::decode::<LinePayload>(&record.payload)?.text,
            Kind::Hook => entry.text = payload::decode::<HookPayload>(&record.payload)?.body,
            Kind::Exit => entry.exit = Some(payload::decode(&record.payload)?),
            Kind::Gap => entry.gap = Some(decode_gap(&record.payload)?),
            Kind::Meta => {}
        }
        Ok(entry)
    }
}

#[derive(Default)]
pub struct Ledger {
    entries: Mutex<Vec<Entry>>,
}

impl Handler for Ledger {
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        let kept = Entry::decode(record).map(|entry| lock(&self.entries).push(entry));
        Box::pin(std::future::ready(kept))
    }
}

impl Ledger {
    /// A copy of what was applied.
    pub fn entries(&self) -> Vec<Entry> {
        lock(&self.entries).clone()
    }

    /// How many records were applied.
    pub fn count(&self) -> usize {
        lock(&self.entries).len()
    }

    /// The text of every entry of `kind`, in applied order.
    pub fn texts(&self, kind: Kind) -> Vec<Vec<u8>> {
        lock(&self.entries)
            .iter()
            .filter(|entry| entry.kind == kind)
            .map(|entry| entry.text.clone())
            .collect()
    }

    /// Every output byte applied.
    pub fn output(&self) -> Vec<u8> {
        self.texts(Kind::Output).concat()
    }

    /// Every hook the daemon acknowledged was applied, in order; others may be there too.
    pub fn acked_applied(&self, acked: &[String]) -> Result<(), String> {
        let applied = self.texts(Kind::Hook);
        let acked: Vec<&[u8]> = acked.iter().map(String::as_bytes).collect();
        let applied: Vec<&[u8]> = applied.iter().map(Vec::as_slice).collect();
        match subsequence_miss(&acked, &applied) {
            None => Ok(()),
            Some(i) => Err(format!("acknowledged hook {i} was never applied")),
        }
    }

    /// Every exit record applied.
    pub fn exits(&self) -> Vec<ExitPayload> {
        lock(&self.entries)
            .iter()
            .filter_map(|entry| entry.exit.clone())
            .collect()
    }

    /// Every gap record applied.
    pub fn gaps(&self) -> Vec<Gap> {
        lock(&self.entries)
            .iter()
            .filter_map(|entry| entry.gap)
            .collect()
    }

    /// Whether any applied text contains `part`.
    pub fn saw(&self, part: &str) -> bool {
        let part = part.as_bytes();
        part.is_empty()
            || lock(&self.entries)
                .iter()
                .any(|entry| entry.text.windows(part.len()).any(|window| window == part))
    }

    /// Why the ledger breaks the delivery contract. Seqs strictly increase (no repeat, no
    /// reorder); with `dense` they also start at 1 and have no hole. At most one exit is applied
    /// and it is last.
    pub fn check(&self, dense: bool) -> Result<(), String> {
        let entries = lock(&self.entries);
        if dense
            && let Some(first) = entries.first()
            && first.seq != 1
        {
            return Err(format!("first seq {}, want 1", first.seq));
        }
        for (index, pair) in entries.windows(2).enumerate() {
            let [before, after] = pair else { continue };
            if after.seq <= before.seq {
                let at = index + 1;
                return Err(format!(
                    "entry {at} seq {} does not follow {}",
                    after.seq, before.seq
                ));
            }
            if dense && after.seq != before.seq + 1 {
                return Err(format!("hole between seq {} and {}", before.seq, after.seq));
            }
            if before.exit.is_some() {
                return Err(format!(
                    "exit at seq {} is not last: seq {} kind {:?} follows",
                    before.seq, after.seq, after.kind
                ));
            }
        }
        Ok(())
    }

    /// Why the hooks answered 200 (`want`, in post order) are not exactly the hooks applied, once
    /// each and in order.
    pub fn hooks_delivered(&self, want: &[String]) -> Result<(), String> {
        let got = self.texts(Kind::Hook);
        if got.len() != want.len() {
            return Err(format!(
                "{} hooks applied, {} acknowledged",
                got.len(),
                want.len()
            ));
        }
        for (index, (got, want)) in got.iter().zip(want).enumerate() {
            if got != want.as_bytes() {
                let got = String::from_utf8_lossy(got);
                return Err(format!("hook {index} is {got:?}, want {want:?}"));
            }
        }
        Ok(())
    }
}
