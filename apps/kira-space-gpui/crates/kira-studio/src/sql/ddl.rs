//! The table and column model the schema features read, from DDL text or cached columns.

use super::nodes::{is_keyword, is_name, parse, qualified, split_composite, unquoted_name};
use super::{Node, NodeKind, SqlDialect};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DdlColumn {
    pub name: String,
    /// The source text up to the first constraint word.
    pub data_type: String,
    pub primary_key: bool,
    pub not_null: bool,
    pub unique: bool,
    /// A `CREATE INDEX` names this column.
    pub indexed: bool,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DdlTable {
    pub name: String,
    /// The schema or database the DDL declared.
    pub schema: Option<String>,
    pub is_view: bool,
    /// Empty for a view from DDL.
    pub columns: Vec<DdlColumn>,
}

impl DdlTable {
    pub fn column(&self, name: &str) -> Option<&DdlColumn> {
        self.columns
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn qualified_name(&self) -> String {
        match &self.schema {
            Some(schema) => format!("{schema}.{}", self.name),
            None => self.name.clone(),
        }
    }

    fn in_schema(&self, schema: &str) -> bool {
        self.schema
            .as_deref()
            .unwrap_or_default()
            .eq_ignore_ascii_case(schema)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DdlSchema {
    pub tables: Vec<DdlTable>,
}

impl DdlSchema {
    fn position(&self, qualifier: Option<&str>, name: &str) -> Option<usize> {
        let named = |t: &DdlTable| t.name.eq_ignore_ascii_case(name);
        qualifier
            .and_then(|q| self.tables.iter().position(|t| named(t) && t.in_schema(q)))
            .or_else(|| self.tables.iter().position(named))
    }

    /// The exact schema first, else the first table of that name.
    pub fn find(&self, qualifier: Option<&str>, name: &str) -> Option<&DdlTable> {
        self.position(qualifier, name).map(|i| &self.tables[i])
    }

    fn find_mut(&mut self, qualifier: Option<&str>, name: &str) -> Option<&mut DdlTable> {
        self.position(qualifier, name).map(|i| &mut self.tables[i])
    }

    fn register(&mut self, table: DdlTable) {
        let same = |t: &&mut DdlTable| {
            t.name.eq_ignore_ascii_case(&table.name)
                && t.in_schema(table.schema.as_deref().unwrap_or_default())
        };
        match self.tables.iter_mut().find(same) {
            Some(held) => *held = table,
            None => self.tables.push(table),
        }
    }
}

/// Words that start a table constraint, never a column.
const TABLE_CONSTRAINTS: &[&str] = &[
    "primary",
    "unique",
    "foreign",
    "constraint",
    "key",
    "check",
    "index",
    "fulltext",
    "spatial",
];

/// Where a declared type ends. Matched by text: a dialect's keyword list can miss one.
const TYPE_STOPS: &[&str] = &[
    "not",
    "primary",
    "key",
    "unique",
    "default",
    "references",
    "check",
    "collate",
    "generated",
    "auto_increment",
    "autoincrement",
    "constraint",
    "comment",
    "materialized",
    "alias",
    "codec",
    "ttl",
];

fn one_of(node: &Node, source: &str, words: &[&str]) -> bool {
    words.contains(&node.text(source).to_lowercase().as_str())
}

fn is_type_stop(node: &Node, source: &str) -> bool {
    match node.kind {
        NodeKind::Null => true,
        NodeKind::Keyword | NodeKind::Identifier => one_of(node, source, TYPE_STOPS),
        _ => false,
    }
}

fn column(segment: &[&Node], source: &str) -> Option<DdlColumn> {
    let (name, rest) = segment.split_first()?;
    let type_end = rest
        .iter()
        .position(|n| is_type_stop(n, source))
        .unwrap_or(rest.len());
    let first = rest[..type_end].first()?;
    let last = rest[..type_end].last()?;
    let mut column = DdlColumn {
        name: unquoted_name(name, source),
        data_type: source[first.from..last.to].to_owned(),
        ..DdlColumn::default()
    };
    let tail = &rest[type_end..];
    for (i, node) in tail.iter().enumerate() {
        let next = tail.get(i + 1).copied();
        if is_keyword(Some(node), "not", source) {
            column.not_null |= next.is_some_and(|n| n.kind == NodeKind::Null);
        } else if is_keyword(Some(node), "primary", source) {
            column.primary_key |= is_keyword(next, "key", source);
        } else if is_keyword(Some(node), "unique", source) {
            column.unique = true;
        }
    }
    Some(column)
}

fn columns(parens: &Node, source: &str) -> Vec<DdlColumn> {
    let inner: Vec<&Node> = parens
        .children
        .iter()
        .filter(|n| !matches!(n.kind, NodeKind::OpenParen | NodeKind::CloseParen))
        .collect();
    inner
        .split(|n| n.text(source) == ",")
        .filter(|segment| {
            segment.first().is_some_and(|head| {
                !(head.kind == NodeKind::Keyword && one_of(head, source, TABLE_CONSTRAINTS))
                    && is_name(head)
            })
        })
        .filter_map(|segment| column(segment, source))
        .collect()
}

/// A forward scan over one statement's tokens: these shapes need no grammar.
struct Cursor<'a> {
    toks: Vec<&'a Node>,
    source: &'a str,
    at: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<&'a Node> {
        self.toks.get(self.at).copied()
    }

    fn next(&mut self) -> Option<&'a Node> {
        let node = self.peek();
        self.at += 1;
        node
    }

    fn eat(&mut self, word: &str) -> bool {
        let found = is_keyword(self.peek(), word, self.source);
        self.at += usize::from(found);
        found
    }

    fn name(&mut self) -> Option<(Option<String>, String)> {
        let name = qualified(self.peek()?, self.source)?;
        self.at += 1;
        Some(name)
    }

    fn parens(&self) -> Option<&'a Node> {
        self.peek().filter(|n| n.kind == NodeKind::Parens)
    }

    fn create(&mut self, schema: &mut DdlSchema) {
        if self.eat("or") {
            self.eat("replace");
        }
        self.eat("unique");
        let is_view = if self.eat("table") {
            false
        } else if self.eat("view") {
            true
        } else {
            if self.eat("index") {
                self.index(schema);
            }
            return;
        };
        while self.eat("if") || self.eat("not") || self.eat("exists") {}
        let Some((qualifier, name)) = self.name() else {
            return;
        };
        let columns = if is_view {
            Vec::new()
        } else {
            let Some(parens) = self.parens() else {
                return;
            };
            columns(parens, self.source)
        };
        schema.register(DdlTable {
            name,
            schema: qualifier,
            is_view,
            columns,
        });
    }

    fn index(&mut self, schema: &mut DdlSchema) {
        if !self.next().is_some_and(is_name) || !self.eat("on") {
            return;
        }
        let Some((qualifier, name)) = self.name() else {
            return;
        };
        let Some(parens) = self.parens() else {
            return;
        };
        let Some(table) = schema.find_mut(qualifier.as_deref(), &name) else {
            return;
        };
        for node in parens.children.iter().filter(|n| is_name(n)) {
            let indexed = unquoted_name(node, self.source);
            if let Some(column) = table
                .columns
                .iter_mut()
                .find(|c| c.name.eq_ignore_ascii_case(&indexed))
            {
                column.indexed = true;
            }
        }
    }

    fn alter(&mut self, schema: &mut DdlSchema) {
        if !self.eat("table") {
            return;
        }
        let Some((qualifier, name)) = self.name() else {
            return;
        };
        let Some(table) = schema.find_mut(qualifier.as_deref(), &name) else {
            return;
        };
        if !self.eat("add") {
            return;
        }
        self.eat("column");
        let rest = self.toks.get(self.at..).unwrap_or_default();
        if rest.first().is_some_and(|n| is_name(n)) {
            table.columns.extend(column(rest, self.source));
        }
    }

    fn comment(&mut self, schema: &mut DdlSchema) {
        if !self.eat("on") || !self.eat("column") {
            return;
        }
        let Some(target) = self
            .next()
            .filter(|n| n.kind == NodeKind::CompositeIdentifier)
        else {
            return;
        };
        let mut parts = split_composite(target, self.source);
        let (Some(column), Some(table)) = (parts.pop(), parts.pop()) else {
            return;
        };
        if !self.eat("is") {
            return;
        }
        let Some(text) = self.next().filter(|n| n.kind == NodeKind::String) else {
            return;
        };
        let raw = text.text(self.source);
        let Some(inner) = raw.get(1..raw.len().saturating_sub(1)) else {
            return;
        };
        if let Some(held) = schema
            .find_mut(parts.pop().as_deref(), &table)
            .and_then(|t| {
                t.columns
                    .iter_mut()
                    .find(|c| c.name.eq_ignore_ascii_case(&column))
            })
        {
            held.description = Some(inner.replace("''", "'"));
        }
    }
}

/// The tables `source` declares. An unrecognised statement contributes nothing.
pub fn parse_ddl(dialect: SqlDialect, source: &str) -> DdlSchema {
    let root = parse(dialect, source);
    let mut schema = DdlSchema::default();
    for statement in &root.children {
        let toks = statement
            .children
            .iter()
            .filter(|n| n.kind != NodeKind::Semicolon)
            .collect();
        let mut cursor = Cursor {
            toks,
            source,
            at: 0,
        };
        if cursor.eat("create") {
            cursor.create(&mut schema);
        } else if cursor.eat("alter") {
            cursor.alter(&mut schema);
        } else if cursor.eat("comment") {
            cursor.comment(&mut schema);
        }
    }
    schema
}
