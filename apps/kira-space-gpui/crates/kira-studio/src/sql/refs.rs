//! The tables each statement's `FROM` and `JOIN` name, and its common table expressions. Subqueries
//! are not walked: a miss is better than a guess.

use std::collections::HashSet;

use super::nodes::{is_keyword, is_name, qualified, unquoted_name};
use super::{Node, NodeKind};

pub(super) struct TableRef {
    pub schema: Option<String>,
    pub name: String,
    pub alias: Option<String>,
    pub from: usize,
}

pub(super) struct StatementRefs<'a> {
    pub statement: &'a Node,
    pub refs: Vec<TableRef>,
    /// Lowercase.
    pub ctes: HashSet<String>,
}

impl StatementRefs<'_> {
    pub(super) fn contains(&self, offset: usize) -> bool {
        self.statement.from <= offset && offset <= self.statement.to
    }

    /// The table `qualifier` stands for, unless a common table expression shadows it.
    pub(super) fn resolve(&self, qualifier: &str) -> Option<&TableRef> {
        self.refs
            .iter()
            .find(|r| {
                r.alias
                    .as_deref()
                    .unwrap_or(&r.name)
                    .eq_ignore_ascii_case(qualifier)
            })
            .filter(|r| !self.is_cte(&r.name))
    }

    pub(super) fn is_cte(&self, name: &str) -> bool {
        self.ctes.contains(&name.to_lowercase())
    }
}

#[derive(PartialEq)]
enum Clause {
    End,
    Join,
    On,
    Using,
}

const END_FROM: &[&str] = &[
    "where",
    "group",
    "having",
    "order",
    "union",
    "intersect",
    "except",
    "all",
    "distinct",
    "limit",
    "offset",
    "fetch",
    "for",
];
const JOIN_START: &[&str] = &["join", "left", "right", "inner", "full", "cross", "natural"];

fn clause(node: &Node, source: &str) -> Option<Clause> {
    if node.kind != NodeKind::Keyword {
        return None;
    }
    let word = node.text(source).to_lowercase();
    let word = word.as_str();
    match word {
        "on" => Some(Clause::On),
        "using" => Some(Clause::Using),
        _ if END_FROM.contains(&word) => Some(Clause::End),
        _ if JOIN_START.contains(&word) => Some(Clause::Join),
        _ => None,
    }
}

fn cte_names(toks: &[&Node], source: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let keyword = |i: usize, word: &str| is_keyword(toks.get(i).copied(), word, source);
    let parens = |i: usize| toks.get(i).is_some_and(|n| n.kind == NodeKind::Parens);
    if !keyword(0, "with") {
        return names;
    }
    let mut i = if keyword(1, "recursive") { 2 } else { 1 };
    while let Some(name) = toks.get(i).filter(|n| is_name(n)) {
        names.insert(unquoted_name(name, source).to_lowercase());
        i += 1;
        // An explicit column list before `AS`.
        if parens(i) {
            i += 1;
        }
        if !keyword(i, "as") || !parens(i + 1) {
            break;
        }
        i += 2;
        if toks.get(i).is_none_or(|n| n.text(source) != ",") {
            break;
        }
        i += 1;
    }
    names
}

/// `[schema.]name [[AS] alias]` at `i`, or a table-valued function call; the tokens it took.
fn one_ref(toks: &[&Node], i: usize, source: &str) -> (Option<TableRef>, usize) {
    let node = toks[i];
    let Some((schema, name)) = qualified(node, source) else {
        return (None, 1);
    };
    if toks.get(i + 1).is_some_and(|n| n.kind == NodeKind::Parens) {
        return (None, 2);
    }
    let named = |at: usize| toks.get(at).filter(|n| is_name(n));
    let (alias, taken) = match named(i + 2) {
        Some(alias) if is_keyword(toks.get(i + 1).copied(), "as", source) => (Some(alias), 3),
        _ => match named(i + 1) {
            Some(alias) => (Some(alias), 2),
            None => (None, 1),
        },
    };
    let table = TableRef {
        schema,
        name,
        alias: alias.map(|a| unquoted_name(a, source)),
        from: node.from,
    };
    (Some(table), taken)
}

fn refs_in(toks: &[&Node], source: &str) -> Vec<TableRef> {
    let mut refs = Vec::new();
    let Some(from) = toks
        .iter()
        .position(|n| is_keyword(Some(n), "from", source))
    else {
        return refs;
    };
    let mut i = from + 1;
    while i < toks.len() {
        match clause(toks[i], source) {
            Some(Clause::End) => break,
            // A join condition's dotted names are no table references.
            Some(Clause::On) => {
                i += 1;
                while toks
                    .get(i)
                    .is_some_and(|n| !matches!(clause(n, source), Some(Clause::End | Clause::Join)))
                {
                    i += 1;
                }
            }
            Some(Clause::Join | Clause::Using) => i += 1,
            None if is_name(toks[i]) || toks[i].kind == NodeKind::CompositeIdentifier => {
                let (table, taken) = one_ref(toks, i, source);
                refs.extend(table);
                i += taken;
            }
            None => i += 1,
        }
    }
    refs
}

/// Every top-level statement of `root`.
pub(super) fn statements_with_refs<'a>(root: &'a Node, source: &str) -> Vec<StatementRefs<'a>> {
    root.children
        .iter()
        .filter(|n| n.kind == NodeKind::Statement)
        .map(|statement| {
            let toks: Vec<&Node> = statement
                .children
                .iter()
                .filter(|n| n.kind != NodeKind::Semicolon)
                .collect();
            StatementRefs {
                statement,
                refs: refs_in(&toks, source),
                ctes: cte_names(&toks, source),
            }
        })
        .collect()
}
