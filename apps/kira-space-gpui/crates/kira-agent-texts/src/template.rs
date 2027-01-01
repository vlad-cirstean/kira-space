//! The only user of the template library. Texts are Go `text/template` syntax, since stored
//! overrides use it and the Go block renders the same ones; this module closes the places where
//! the library accepts or does something Go does not.

use std::collections::HashSet;
use std::io;

use gotmpl::parse::{
    BranchNode, CommandNode, DefineNode, Expr, ListNode, Node, Parser, PipeNode, Pos, SmolStr,
};
use gotmpl::{MissingKey, Template, TemplateError, Value};
use serde_json::Value as Json;

use crate::vars::{Record, Shape};

pub(crate) type Data = Value;

/// Go's limit on loop rounds is none; a text of the user must not run for long.
const MAX_ROUNDS: u64 = 100_000;
const MAX_OUTPUT_BYTES: usize = 1 << 20;
/// Deepest include chain followed while placing an error.
const MAX_PLACE_DEPTH: usize = 20;
const FUNCTIONS: &[&str] = &[
    "and", "call", "eq", "ge", "gt", "html", "inc", "index", "join", "js", "le", "len", "lt", "ne",
    "not", "or", "print", "printf", "println", "slice", "urlquery",
];
/// Stands for the missing argument of `{{template "x"}}`: Go passes no data, the library passes
/// the current one. No text can name it, for it is not in [`FUNCTIONS`].
const NO_DATA: &str = "kiraNoData";
const END_MARK: &str = "\u{fdd3}end";
const STUB: &str = "kira:root";

/// The template value of `json`, whose shape is `record`.
pub(crate) fn data(record: &'static Record, json: &Json) -> Data {
    value(Shape::Record(record), json)
}

fn value(shape: Shape, json: &Json) -> Value {
    match shape {
        Shape::Bool => Value::Bool(json.as_bool().unwrap_or_default()),
        Shape::Int => Value::Int(json.as_i64().unwrap_or_default()),
        Shape::Str => Value::String(json.as_str().unwrap_or_default().into()),
        Shape::List(of) => Value::List(
            json.as_array()
                .map(|list| list.iter().map(|item| value(*of, item)).collect::<Vec<_>>())
                .unwrap_or_default()
                .into(),
        ),
        Shape::Record(record) => Value::Map(std::sync::Arc::new(
            record
                .fields
                .iter()
                .map(|field| {
                    let item = json.get(field.json).unwrap_or(&Json::Null);
                    (field.name.into(), value(field.shape, item))
                })
                .collect(),
        )),
    }
}

/// Why a set of texts does not parse or run.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The text of entry `id` does not parse.
    Parse {
        id: String,
        line: usize,
        cause: String,
    },
    /// An include names no entry.
    Unknown {
        name: String,
    },
    Run(TemplateError),
}

impl From<TemplateError> for Failure {
    fn from(error: TemplateError) -> Self {
        Self::Run(error)
    }
}

impl Failure {
    /// A word for the log, which holds no text of the user.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "parse",
            Self::Unknown { .. } => "unknown include",
            Self::Run(_) => "run",
        }
    }
}

struct Syntax {
    line: usize,
    cause: String,
}

fn raw_parse(text: &str) -> Result<(ListNode, Vec<DefineNode>), Syntax> {
    Parser::new(text, "{{", "}}")
        .and_then(Parser::parse)
        .map_err(|error| match error {
            TemplateError::Parse { line, message, .. } => Syntax {
                line,
                cause: message,
            },
            TemplateError::Lex { line, message, .. } => Syntax {
                line,
                cause: message,
            },
            other => Syntax {
                line: 0,
                cause: other.to_string(),
            },
        })
}

fn is_end_mark(node: &Node) -> bool {
    let Node::Action(action) = node else {
        return false;
    };
    matches!(
        action.pipe.commands.as_slice(),
        [command] if matches!(command.args.as_slice(), [Expr::String(_, s)] if &**s == END_MARK)
    )
}

enum Marked {
    /// The mark closes the top level: every block is closed.
    Closed,
    /// The mark sits inside a block.
    Nested,
    /// Parsing stopped before it, at an `end` or `else` that closes nothing.
    Cut,
}

/// The library takes end of input, `{{end}}` and `{{else}}` alike as the end of a list, so an
/// action appended to the text shows where its parse really ended.
fn marked(text: &str) -> Option<Marked> {
    let (top, defines) = raw_parse(&format!("{text}\n{{{{\"{END_MARK}\"}}}}")).ok()?;
    if top.nodes.last().is_some_and(is_end_mark) {
        return Some(Marked::Closed);
    }
    let mut nested = false;
    for list in std::iter::once(&top).chain(defines.iter().map(|define| &define.body)) {
        each_node(list, &mut |node| nested |= is_end_mark(node));
    }
    Some(if nested { Marked::Nested } else { Marked::Cut })
}

fn lines(text: &str) -> usize {
    text.matches('\n').count() + 1
}

/// The first `end` or `else` that closes nothing.
fn stray(text: &str) -> Syntax {
    for (at, _) in text.match_indices("}}") {
        let head = &text[..at + 2];
        if !matches!(marked(head), Some(Marked::Cut)) {
            continue;
        }
        let action = head.rfind("{{").map_or("", |open| &head[open + 2..]);
        let word = action.trim_start_matches('-').trim_start();
        let word = if word.starts_with("else") {
            "{{else}}"
        } else {
            "{{end}}"
        };
        return Syntax {
            line: lines(head),
            cause: format!("unexpected {word}"),
        };
    }
    Syntax {
        line: lines(text),
        cause: "unexpected {{end}}".into(),
    }
}

/// Every node of `list`, blocks included.
fn each_node<'a>(list: &'a ListNode, visit: &mut impl FnMut(&'a Node)) {
    for node in &list.nodes {
        visit(node);
        match node {
            Node::List(inner) => each_node(inner, visit),
            Node::If(branch) | Node::Range(branch) | Node::With(branch) => {
                each_node(&branch.body, visit);
                if let Some(other) = &branch.else_body {
                    each_node(other, visit);
                }
            }
            _ => {}
        }
    }
}

/// The checks Go makes while it parses and the library leaves to a run: every function exists and
/// every variable is declared.
fn check_names(list: &ListNode, scope: &mut Vec<SmolStr>) -> Result<(), Syntax> {
    for node in &list.nodes {
        match node {
            Node::Action(action) => check_pipe(&action.pipe, scope)?,
            Node::Template(call) => {
                if let Some(pipe) = &call.pipe {
                    check_pipe(pipe, scope)?;
                }
            }
            Node::If(branch) | Node::Range(branch) | Node::With(branch) => {
                let outer = scope.len();
                check_pipe(&branch.pipe, scope)?;
                check_names(&branch.body, scope)?;
                if let Some(other) = &branch.else_body {
                    check_names(other, scope)?;
                }
                scope.truncate(outer);
            }
            Node::List(inner) => check_names(inner, scope)?,
            _ => {}
        }
    }
    Ok(())
}

fn check_pipe(pipe: &PipeNode, scope: &mut Vec<SmolStr>) -> Result<(), Syntax> {
    for command in &pipe.commands {
        for arg in &command.args {
            check_expr(arg, scope)?;
        }
    }
    if pipe.is_assign {
        for name in &pipe.decl {
            declared(name, pipe.pos, scope)?;
        }
    } else {
        scope.extend(pipe.decl.iter().cloned());
    }
    Ok(())
}

fn declared(name: &SmolStr, pos: Pos, scope: &[SmolStr]) -> Result<(), Syntax> {
    if name == "$" || scope.contains(name) {
        return Ok(());
    }
    Err(Syntax {
        line: pos.line,
        cause: format!("undefined variable \"{name}\""),
    })
}

fn check_expr(expr: &Expr, scope: &mut Vec<SmolStr>) -> Result<(), Syntax> {
    match expr {
        Expr::Identifier(pos, name) if !FUNCTIONS.contains(&name.as_str()) => Err(Syntax {
            line: pos.line,
            cause: format!("function \"{name}\" not defined"),
        }),
        Expr::Variable(pos, name, _) => declared(name, *pos, scope),
        Expr::Pipe(_, pipe) => check_pipe(pipe, scope),
        Expr::Chain(_, inner, _) => check_expr(inner, scope),
        _ => Ok(()),
    }
}

fn parse_tree(text: &str) -> Result<ListNode, Syntax> {
    let (tree, _) = raw_parse(text)?;
    match marked(text) {
        Some(Marked::Closed) | None => {}
        Some(Marked::Nested) => {
            return Err(Syntax {
                line: lines(text),
                cause: "unexpected EOF".into(),
            });
        }
        Some(Marked::Cut) => return Err(stray(text)),
    }
    check_names(&tree, &mut Vec::new())?;
    Ok(tree)
}

fn include_names(list: &ListNode) -> Vec<&str> {
    let mut out = Vec::new();
    each_node(list, &mut |node| {
        if let Node::Template(call) = node {
            out.push(call.name.as_str());
        }
    });
    out
}

/// The entries `text` includes itself; a text that does not parse includes nothing.
pub(crate) fn direct_includes(text: &str) -> Vec<String> {
    parse_tree(text).map_or_else(
        |_| Vec::new(),
        |tree| include_names(&tree).iter().map(|&n| n.to_owned()).collect(),
    )
}

pub(crate) fn includes_any(text: &str) -> bool {
    !direct_includes(text).is_empty()
}

fn pass_no_data(list: &mut ListNode) {
    for node in &mut list.nodes {
        match node {
            Node::Template(call) if call.pipe.is_none() => {
                let pos = call.pos;
                call.pipe = Some(PipeNode {
                    pos,
                    decl: Vec::new(),
                    commands: vec![CommandNode {
                        pos,
                        args: vec![Expr::Identifier(pos, NO_DATA.into())],
                    }],
                    is_assign: false,
                });
            }
            Node::List(inner) => pass_no_data(inner),
            Node::If(branch) | Node::Range(branch) | Node::With(branch) => {
                pass_no_data(&mut branch.body);
                if let Some(other) = &mut branch.else_body {
                    pass_no_data(other);
                }
            }
            _ => {}
        }
    }
}

/// An entry's text with every text it includes, parsed.
pub(crate) struct Set {
    root: String,
    /// The root first, then each include once: its id, text and tree.
    parts: Vec<(String, String, ListNode)>,
}

impl Set {
    pub(crate) fn parse(root: &str, texts: &dyn Fn(&str) -> String) -> Result<Self, Failure> {
        let part = |id: &str| {
            let text = texts(id);
            parse_tree(&text)
                .map(|tree| (id.to_owned(), text, tree))
                .map_err(|syntax| Failure::Parse {
                    id: id.to_owned(),
                    line: syntax.line,
                    cause: syntax.cause,
                })
        };
        let mut parts = vec![part(root)?];
        let mut seen = HashSet::from([root.to_owned()]);
        let mut at = 0;
        while let Some((_, _, tree)) = parts.get(at) {
            let names: Vec<String> = include_names(tree).iter().map(|&n| n.to_owned()).collect();
            for name in names {
                if !seen.insert(name.clone()) {
                    continue;
                }
                if crate::registry::entry(&name).is_none() {
                    return Err(Failure::Unknown { name });
                }
                parts.push(part(&name)?);
            }
            at += 1;
        }
        Ok(Self {
            root: root.to_owned(),
            parts,
        })
    }

    /// The top-level fields the root reads: dot outside any `range` or `with`, and `$`.
    pub(crate) fn root_fields(&self) -> HashSet<String> {
        let mut used = HashSet::new();
        if let Some((_, _, tree)) = self.parts.first() {
            fields_of(tree, 0, &mut used);
        }
        used
    }

    /// The entries the root includes itself.
    pub(crate) fn root_includes(&self) -> Vec<&str> {
        self.parts
            .first()
            .map(|(_, _, tree)| include_names(tree))
            .unwrap_or_default()
    }

    pub(crate) fn run(&self, data: &Data) -> Result<String, TemplateError> {
        let mut template = Template::new(STUB)
            .missing_key(MissingKey::Error)
            .max_range_iters(MAX_ROUNDS)
            .func(NO_DATA, |_| Ok(Value::Nil))
            .func("inc", |args| match args {
                [Value::Int(i)] => Ok(Value::Int(i.saturating_add(1))),
                _ => Err(TemplateError::Exec("inc: expected int".into())),
            })
            .func("join", join)
            .parse(&format!("{{{{template \"{}\" .}}}}", self.root))?;
        for (id, _, tree) in &self.parts {
            let mut tree = tree.clone();
            pass_no_data(&mut tree);
            template = template.add_parse_tree(id, tree);
        }
        let mut out = Capped(Vec::new());
        template.execute(&mut out, data)?;
        Ok(String::from_utf8_lossy(&out.0).into_owned())
    }

    /// Where in the root's text a run failed and why, in Go's words for an unknown field. Line and
    /// column are 0 when the place is not in the root or not known.
    pub(crate) fn place(&self, record: &'static Record, error: &TemplateError) -> Place {
        let said = error.to_string();
        let field = match error {
            TemplateError::MissingKey { key } => Some(key.clone()),
            TemplateError::Exec(message) => message
                .strip_prefix("can't evaluate field ")
                .and_then(|rest| rest.split_once(" in type "))
                .map(|(field, _)| field.to_owned()),
            _ => None,
        };
        let found = field.and_then(|field| {
            let (_, _, tree) = self.parts.first()?;
            let mut walk = Walk {
                set: self,
                field: &field,
                name: &self.root,
                root: Some(Shape::Record(record)),
                vars: Vec::new(),
                depth: 0,
            };
            walk.list(tree, Some(Shape::Record(record))).err()
        });
        let Some(found) = found else {
            let cause = said.strip_prefix("execution error: ").unwrap_or(&said);
            return Place {
                line: 0,
                col: 0,
                cause: cause.to_owned(),
            };
        };
        let (mut line, mut col) = (0, 0);
        if found.name == self.root
            && let Some((_, text, _)) = self.parts.first()
            && let Some(before) = text.get(..found.offset)
        {
            line = lines(before);
            col = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
        }
        Place {
            line,
            col,
            cause: format!(
                "executing \"{}\" at <{}>: can't evaluate field {} in type {}",
                found.name,
                found.shown,
                found.field,
                found.on.type_name()
            ),
        }
    }
}

pub(crate) struct Place {
    pub(crate) line: usize,
    pub(crate) col: usize,
    pub(crate) cause: String,
}

fn join(args: &[Value]) -> Result<Value, TemplateError> {
    let [Value::List(list), Value::String(with)] = args else {
        return Err(TemplateError::Exec(
            "join: expected []string, string".into(),
        ));
    };
    let mut out = Vec::with_capacity(list.len());
    for item in list.iter() {
        let Value::String(item) = item else {
            return Err(TemplateError::Exec("join: expected []string".into()));
        };
        out.push(item.to_string());
    }
    Ok(Value::String(out.join(with).into()))
}

struct Capped(Vec<u8>);

impl io::Write for Capped {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > MAX_OUTPUT_BYTES {
            return Err(io::Error::other("the rendered text is too long"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn fields_of(list: &ListNode, depth: usize, used: &mut HashSet<String>) {
    for node in &list.nodes {
        match node {
            Node::Action(action) => pipe_fields(&action.pipe, depth, used),
            Node::Template(call) => {
                if let Some(pipe) = &call.pipe {
                    pipe_fields(pipe, depth, used);
                }
            }
            Node::If(branch) => branch_fields(branch, depth, depth, used),
            Node::Range(branch) | Node::With(branch) => {
                branch_fields(branch, depth, depth + 1, used);
            }
            Node::List(inner) => fields_of(inner, depth, used),
            _ => {}
        }
    }
}

fn branch_fields(branch: &BranchNode, depth: usize, body: usize, used: &mut HashSet<String>) {
    pipe_fields(&branch.pipe, depth, used);
    fields_of(&branch.body, body, used);
    if let Some(other) = &branch.else_body {
        fields_of(other, depth, used);
    }
}

fn pipe_fields(pipe: &PipeNode, depth: usize, used: &mut HashSet<String>) {
    for arg in pipe.commands.iter().flat_map(|command| &command.args) {
        expr_fields(arg, depth, used);
    }
}

fn expr_fields(expr: &Expr, depth: usize, used: &mut HashSet<String>) {
    match expr {
        Expr::Field(_, path) if depth == 0 => {
            used.extend(path.first().map(ToString::to_string));
        }
        Expr::Variable(_, name, path) if name == "$" => {
            used.extend(path.first().map(ToString::to_string));
        }
        Expr::Pipe(_, pipe) => pipe_fields(pipe, depth, used),
        Expr::Chain(_, inner, _) => expr_fields(inner, depth, used),
        _ => {}
    }
}

/// The first use of a field its value lacks, found by following the variables' shape.
struct Found {
    name: String,
    shown: String,
    offset: usize,
    field: String,
    on: Shape,
}

struct Walk<'a> {
    set: &'a Set,
    field: &'a str,
    name: &'a str,
    root: Option<Shape>,
    vars: Vec<(SmolStr, Option<Shape>)>,
    depth: usize,
}

/// `None` is a value whose shape the walk does not follow.
type Typed = Result<Option<Shape>, Box<Found>>;

fn element(shape: Option<Shape>) -> Option<Shape> {
    match shape {
        Some(Shape::List(of)) => Some(*of),
        Some(Shape::Int) => Some(Shape::Int),
        _ => None,
    }
}

/// The value a chain's error is reported at: the last one its pipeline evaluated.
fn last_leaf(expr: &Expr) -> (String, usize) {
    match expr {
        Expr::Pipe(_, pipe) => pipe
            .commands
            .last()
            .and_then(|command| command.args.last())
            .map_or_else(|| (String::new(), 0), last_leaf),
        Expr::Number(pos, gotmpl::parse::Number::Int(n)) => (n.to_string(), pos.offset),
        Expr::Identifier(pos, name) => (name.to_string(), pos.offset),
        other => (".".into(), other.pos().offset),
    }
}

impl Walk<'_> {
    fn follow(
        &self,
        mut shape: Option<Shape>,
        path: &[SmolStr],
        head: &str,
        mut offset: usize,
        shown_as: Option<&(String, usize)>,
    ) -> Typed {
        let mut shown = head.to_owned();
        for segment in path {
            shown.push('.');
            shown.push_str(segment);
            let Some(on) = shape else { return Ok(None) };
            let found = match on {
                Shape::Record(record) => record.field(segment).map(|field| field.shape),
                _ => None,
            };
            if found.is_none() {
                if segment != self.field {
                    return Ok(None);
                }
                let (shown, offset) = shown_as.cloned().unwrap_or((shown, offset));
                return Err(Box::new(Found {
                    name: self.name.to_owned(),
                    shown,
                    offset,
                    field: segment.to_string(),
                    on,
                }));
            }
            shape = found;
            offset += segment.len() + 1;
        }
        Ok(shape)
    }

    fn expr(&mut self, expr: &Expr, dot: Option<Shape>) -> Typed {
        match expr {
            Expr::Dot(_) => Ok(dot),
            Expr::Field(pos, path) => self.follow(dot, path, "", pos.offset, None),
            Expr::Variable(pos, name, path) => {
                let shape = if name == "$" {
                    self.root
                } else {
                    self.vars
                        .iter()
                        .rev()
                        .find(|(v, _)| v == name)
                        .and_then(|(_, shape)| *shape)
                };
                self.follow(shape, path, name, pos.offset + name.len(), None)
            }
            Expr::Pipe(_, pipe) => self.pipe(pipe, dot),
            Expr::Chain(_, inner, path) => {
                let shape = self.expr(inner, dot)?;
                let shown = last_leaf(inner);
                self.follow(shape, path, "", 0, Some(&shown))
            }
            Expr::String(..) => Ok(Some(Shape::Str)),
            Expr::Bool(..) => Ok(Some(Shape::Bool)),
            _ => Ok(None),
        }
    }

    fn pipe(&mut self, pipe: &PipeNode, dot: Option<Shape>) -> Typed {
        let mut out = None;
        for command in &pipe.commands {
            let mut args = Vec::with_capacity(command.args.len());
            for arg in &command.args {
                args.push(self.expr(arg, dot)?);
            }
            out = match command.args.first() {
                Some(Expr::Identifier(_, name)) => match name.as_str() {
                    "index" => element(args.get(1).copied().flatten()),
                    "len" | "inc" => Some(Shape::Int),
                    _ => None,
                },
                _ => args.first().copied().flatten(),
            };
        }
        Ok(out)
    }

    fn list(&mut self, list: &ListNode, dot: Option<Shape>) -> Result<(), Box<Found>> {
        for node in &list.nodes {
            match node {
                Node::Action(action) => {
                    let shape = self.pipe(&action.pipe, dot)?;
                    self.vars
                        .extend(action.pipe.decl.iter().map(|v| (v.clone(), shape)));
                }
                Node::If(branch) => self.branch(branch, dot, |_| dot)?,
                Node::With(branch) => self.branch(branch, dot, |shape| shape)?,
                Node::Range(branch) => self.branch(branch, dot, element)?,
                Node::Template(call) => {
                    let Some(pipe) = &call.pipe else { continue };
                    let next = self.pipe(pipe, dot)?;
                    let part = self
                        .set
                        .parts
                        .iter()
                        .find(|(id, _, _)| id == call.name.as_str());
                    if let Some((id, _, tree)) = part
                        && self.depth < MAX_PLACE_DEPTH
                    {
                        let mut walk = Walk {
                            set: self.set,
                            field: self.field,
                            name: id,
                            root: next,
                            vars: Vec::new(),
                            depth: self.depth + 1,
                        };
                        walk.list(tree, next)?;
                    }
                }
                Node::List(inner) => self.list(inner, dot)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn branch(
        &mut self,
        branch: &BranchNode,
        dot: Option<Shape>,
        inner: impl Fn(Option<Shape>) -> Option<Shape>,
    ) -> Result<(), Box<Found>> {
        let outer = self.vars.len();
        let shape = self.pipe(&branch.pipe, dot)?;
        let body = inner(shape);
        match branch.pipe.decl.as_slice() {
            [index, item] => {
                self.vars.push((index.clone(), Some(Shape::Int)));
                self.vars.push((item.clone(), body));
            }
            [one] => self.vars.push((one.clone(), body)),
            _ => {}
        }
        self.list(&branch.body, body)?;
        if let Some(other) = &branch.else_body {
            self.list(other, dot)?;
        }
        self.vars.truncate(outer);
        Ok(())
    }
}
