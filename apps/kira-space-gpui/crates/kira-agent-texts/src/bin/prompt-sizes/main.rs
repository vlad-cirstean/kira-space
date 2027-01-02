//! Prints each entry's rendered default size: id, characters and estimated tokens (a third of the
//! characters, rounded up). With `--compare` it prints what changed since a snapshot and fails on a
//! lost protected token.

#![forbid(unsafe_code)]

mod textloss;

use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use kira_agent_texts::{Entry, entries, render_example};
use kira_files::{Service, WriteOptions};
use serde::{Deserialize, Serialize};

const ALLOWED: &str = "apps/kira-space-gpui/crates/kira-agent-texts/testdata/allowed-losses.tsv";

#[derive(Serialize, Deserialize)]
struct Size {
    default: String,
    chars: usize,
    tokens: usize,
}

#[derive(Default)]
struct Args {
    prefix: String,
    snapshot: Option<PathBuf>,
    compare: Option<PathBuf>,
    allowed: Option<PathBuf>,
}

type Failed = Box<dyn std::error::Error>;

fn args() -> Result<Args, Failed> {
    let mut out = Args::default();
    let mut words = std::env::args().skip(1);
    while let Some(flag) = words.next() {
        let value = words
            .next()
            .ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.trim_start_matches('-') {
            "prefix" => out.prefix = value,
            "snapshot" => out.snapshot = Some(value.into()),
            "compare" => out.compare = Some(value.into()),
            "allowed" => out.allowed = Some(value.into()),
            _ => return Err(format!("unknown flag {flag}").into()),
        }
    }
    Ok(out)
}

/// An entry's argument names: its own for a tool, its siblings' for an argument.
fn fields_of(entry: &Entry) -> Vec<&'static str> {
    let tool = if entry.parent.is_empty() {
        entry.id
    } else {
        entry.parent
    };
    entries()
        .iter()
        .filter(|other| other.parent == tool && !other.field.is_empty())
        .map(|other| other.field)
        .collect()
}

fn read(file: &Path) -> Result<Vec<u8>, Failed> {
    let path = std::path::absolute(file)?;
    Ok(Service::host().read(&path, 0)?.0)
}

/// The `id<tab>token` pairs whose loss is explained.
fn allowed(file: &Path) -> HashSet<(String, String)> {
    // No file explains nothing.
    let raw = read(file).unwrap_or_default();
    String::from_utf8_lossy(&raw)
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut columns = line.split('\t');
            Some((columns.next()?.to_owned(), columns.next()?.to_owned()))
        })
        .collect()
}

fn percent(before: usize, after: usize) -> f64 {
    // A size in characters fits.
    let size = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    if before == 0 {
        return 0.0;
    }
    (size(after) - size(before)) * 100.0 / size(before)
}

fn compare(
    out: &mut impl Write,
    args: &Args,
    file: &Path,
    now: &BTreeMap<&'static str, (&Entry, Size)>,
) -> Result<ExitCode, Failed> {
    let before: BTreeMap<String, Size> = serde_json::from_slice(&read(file)?)?;
    let allowed = allowed(args.allowed.as_deref().unwrap_or(Path::new(ALLOWED)));
    let loss = textloss::Loss::new()?;
    let (mut was, mut is, mut changed) = ((0, 0), (0, 0), 0);
    let mut problems = Vec::new();
    writeln!(
        out,
        "id\tbefore chars\tafter chars\tbefore tok\tafter tok\tchange"
    )?;
    for (&id, (entry, a)) in now {
        let Some(b) = before.get(id) else {
            writeln!(out, "{id}\t-\t{}\t-\t{}\tnew", a.chars, a.tokens)?;
            continue;
        };
        was = (was.0 + b.chars, was.1 + b.tokens);
        is = (is.0 + a.chars, is.1 + a.tokens);
        if a.default == b.default {
            continue;
        }
        changed += 1;
        writeln!(
            out,
            "{id}\t{}\t{}\t{}\t{}\t{:+.1}%",
            b.chars,
            a.chars,
            b.tokens,
            a.tokens,
            percent(b.chars, a.chars)
        )?;
        for token in loss.lost(&b.default, &a.default, &fields_of(entry)) {
            if !allowed.contains(&(id.to_owned(), token.clone())) {
                problems.push(format!("{id}: lost {token}"));
            }
        }
    }
    writeln!(
        out,
        "total\t{}\t{}\t{}\t{}\t{:+.1}%\t({changed} entries changed)",
        was.0,
        is.0,
        was.1,
        is.1,
        percent(was.0, is.0)
    )?;
    if problems.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let mut errors = io::stderr().lock();
    writeln!(errors, "{}", problems.join("\n"))?;
    writeln!(
        errors,
        "prompt-sizes: {} unexplained protected-token loss(es); restore or list in the allowed file",
        problems.len()
    )?;
    Ok(ExitCode::FAILURE)
}

fn run() -> Result<ExitCode, Failed> {
    let args = args()?;
    let mut now = BTreeMap::new();
    for entry in entries().iter().filter(|e| e.id.starts_with(&args.prefix)) {
        let text = render_example(entry).ok_or_else(|| format!("{} does not render", entry.id))?;
        let chars = text.chars().count();
        let size = Size {
            default: entry.default.to_owned(),
            chars,
            tokens: chars.div_ceil(3),
        };
        now.insert(entry.id, (entry, size));
    }
    let mut out = io::stdout().lock();
    if args.compare.is_none() {
        let (mut chars, mut tokens) = (0, 0);
        for entry in entries() {
            let Some((_, size)) = now.get(entry.id) else {
                continue;
            };
            writeln!(out, "{}\t{}\t{}", entry.id, size.chars, size.tokens)?;
            (chars, tokens) = (chars + size.chars, tokens + size.tokens);
        }
        writeln!(out, "total\t{chars}\t{tokens}")?;
    }
    if let Some(file) = &args.snapshot {
        let sizes: BTreeMap<_, _> = now.iter().map(|(id, (_, size))| (id, size)).collect();
        let mut json = serde_json::to_vec(&sizes)?;
        json.push(b'\n');
        Service::host().write(&std::path::absolute(file)?, &json, &WriteOptions::default())?;
    }
    match &args.compare {
        Some(file) => compare(&mut out, &args, file, &now),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            // Nothing is left to tell when stderr is closed.
            writeln!(io::stderr(), "prompt-sizes: {error}").ok();
            ExitCode::from(2)
        }
    }
}
