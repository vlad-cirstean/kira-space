//! The leaves a config form writes and the diff that turns a model change into file edits. Edits
//! become server-side node edits, so comments and key order of the file survive.

use kira_wire::Json;
use kira_wire::configfs::Edit;

/// A key default: writing it removes the key.
#[derive(Clone, Copy)]
pub enum KeyDefault {
    Never,
    Str(&'static str),
    Bool(bool),
    Int(i64),
}

#[derive(Clone, Copy)]
pub struct Leaf {
    path: &'static [&'static str],
    empty_removes: bool,
    default: KeyDefault,
    /// A mapping whose children have leaves of their own: this one only adds or removes it.
    presence: bool,
    /// Exclusive partners: a non-empty write of this leaf removes each of them.
    clears: &'static [&'static [&'static str]],
}

pub const fn leaf(path: &'static [&'static str], default: KeyDefault) -> Leaf {
    Leaf {
        path,
        empty_removes: false,
        default,
        presence: false,
        clears: &[],
    }
}

pub const fn optional(path: &'static [&'static str]) -> Leaf {
    Leaf {
        path,
        empty_removes: true,
        default: KeyDefault::Never,
        presence: false,
        clears: &[],
    }
}

/// [`optional`] with the keys a written value replaces.
pub const fn exclusive(
    path: &'static [&'static str],
    clears: &'static [&'static [&'static str]],
) -> Leaf {
    Leaf {
        path,
        empty_removes: true,
        default: KeyDefault::Never,
        presence: false,
        clears,
    }
}

pub const fn mapping(path: &'static [&'static str]) -> Leaf {
    Leaf {
        path,
        empty_removes: false,
        default: KeyDefault::Never,
        presence: true,
        clears: &[],
    }
}

fn get<'a>(root: &'a Json, path: &[&str]) -> Option<&'a Json> {
    path.iter()
        .try_fold(root, |at, key| at.as_object().and_then(|map| map.get(*key)))
}

fn is_empty(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null) => true,
        Some(Json::String(text)) => text.is_empty(),
        Some(Json::Array(items)) => items.is_empty(),
        Some(_) => false,
    }
}

/// Numbers compare by value: the model writes `5` where the file read `5.0`.
fn same(a: Option<&Json>, b: Option<&Json>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if a.is_number() && b.is_number() => a.as_f64() == b.as_f64(),
        (a, b) => a == b,
    }
}

fn is_default(value: Option<&Json>, default: KeyDefault) -> bool {
    let Some(value) = value else {
        return false;
    };
    match default {
        KeyDefault::Never => false,
        KeyDefault::Str(d) => value.as_str() == Some(d),
        KeyDefault::Bool(d) => value.as_bool() == Some(d),
        KeyDefault::Int(d) => value.as_f64() == Some(d as f64),
    }
}

fn edit(path: &[&str], value: Option<&Json>) -> Edit {
    Edit {
        path: path.iter().map(|&key| key.to_owned()).collect(),
        value: value.cloned().unwrap_or_default(),
        unset: value.is_none(),
    }
}

/// The edits taking `base` to `model` over `leaves`.
pub fn diff(leaves: &[Leaf], base: &Json, model: &Json) -> Vec<Edit> {
    let mut edits = Vec::new();
    for spec in leaves {
        let next = get(model, spec.path);
        let held = get(base, spec.path);
        if spec.presence {
            let (had, has) = (!is_empty(held), !is_empty(next));
            if had != has {
                edits.push(edit(spec.path, next.filter(|_| has)));
            }
            continue;
        }
        if same(next, held) {
            continue;
        }
        let removed = is_default(next, spec.default)
            || (is_empty(next) && (spec.empty_removes || matches!(next, None | Some(Json::Null))));
        edits.push(edit(spec.path, next.filter(|_| !removed)));
        if !removed && !is_empty(next) {
            edits.extend(spec.clears.iter().map(|partner| edit(partner, None)));
        }
    }
    edits
}

/// Whether the problem at JSON pointer `path` is `pointer` or sits under it.
pub fn covers(path: &str, pointer: &str) -> bool {
    path.strip_prefix(pointer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}
