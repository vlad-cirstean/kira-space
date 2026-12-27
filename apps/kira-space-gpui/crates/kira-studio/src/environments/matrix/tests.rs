use std::collections::HashSet;

use kira_wire::model::{Variable, VariableScope};

use super::{Lock, Matrix, Owner};

fn owner(id: &str, scope: VariableScope) -> Owner {
    Owner {
        scope,
        id: id.to_owned(),
        name: id.to_owned(),
        file: String::new(),
        color: String::new(),
        is_active: false,
        broken: false,
    }
}

fn var(name: &str, secret: bool, set: bool) -> Variable {
    Variable {
        name: name.to_owned(),
        is_secret: secret,
        secret_set: set,
        ..Variable::default()
    }
}

#[test]
fn locks_and_missing_cells() {
    let col = vec![var("host", false, false), var("key", true, true)];
    let a = vec![var("key", true, false)];
    let b = vec![var("host", true, true), var("extra", false, false)];
    let matrix = Matrix::new(
        vec![
            owner("col", VariableScope::COLLECTION),
            owner("a", VariableScope::ENVIRONMENT),
            owner("b", VariableScope::ENVIRONMENT),
        ],
        |id| match id {
            "col" => &col,
            "a" => &a,
            _ => &b,
        },
        HashSet::new(),
    );
    assert_eq!(matrix.lock("host"), Lock::Mixed);
    assert_eq!(matrix.lock("key"), Lock::All);
    // a: unset key secret. b: key missing on an all-secret row. a: extra has no default.
    assert_eq!(matrix.missing(), 3);
    assert_eq!(matrix.filtered(" KE "), ["key"]);
    assert!(!matrix.overridden_everywhere("key"));
}
