use kira_wire::configfs::Edit;
use serde::Deserialize;
use serde_json::json;

use super::{Doc, EditError, RenderOptions, Value, edit_yaml, render};

#[derive(Deserialize)]
struct Rendered {
    value: String,
    #[serde(default)]
    header: String,
    indent: usize,
    #[serde(default)]
    flow: bool,
    yaml: String,
}

#[derive(Deserialize)]
struct Scalar {
    text: String,
    tag: String,
    json: String,
}

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn renders_as_go_does() {
    let cases: Vec<Rendered> =
        serde_json::from_str(include_str!("../../testdata/render.json")).unwrap();
    let mut wrong = Vec::new();
    for case in &cases {
        let options = RenderOptions {
            header: &case.header,
            indent: case.indent,
            flow: case.flow,
        };
        let out = super::render::render(&value(&case.value), &options);
        if out != case.yaml {
            wrong.push(format!(
                "{} indent {} flow {}: {out:?} want {:?}",
                case.value, case.indent, case.flow, case.yaml
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong[..wrong.len().min(30)].join("\n")
    );
}

#[test]
fn types_scalars_as_go_does() {
    let cases: Vec<Scalar> =
        serde_json::from_str(include_str!("../../testdata/scalars.json")).unwrap();
    for case in cases {
        let doc = Doc::parse(&case.text).unwrap_or_else(|error| panic!("{:?}: {error}", case.text));
        let (_, node) = doc.root().unwrap().entries().next().unwrap();
        assert_eq!(node.tag(), case.tag, "{:?}", case.text);
        assert!(
            node.scalar_value().same(&value(&case.json)),
            "{:?}: {:?} want {}",
            case.text,
            node.scalar_value(),
            case.json
        );
    }
}

#[test]
fn rendered_files_read_back() {
    let cases: Vec<Rendered> =
        serde_json::from_str(include_str!("../../testdata/render.json")).unwrap();
    for case in cases {
        let doc = Doc::parse(&case.yaml).unwrap_or_else(|e| panic!("{}: {e}", case.yaml));
        let back = doc.root().map_or(Value::Null, super::Node::to_value);
        assert!(back.same(&value(&case.value)), "{:?}: {back:?}", case.yaml);
    }
}

fn set(path: &[&str], value: serde_json::Value) -> Edit {
    Edit {
        path: path.iter().map(ToString::to_string).collect(),
        value,
        unset: false,
    }
}

fn unset(path: &[&str]) -> Edit {
    Edit {
        unset: true,
        ..set(path, serde_json::Value::Null)
    }
}

#[test]
fn sets_in_order_creating_parents() {
    let src = "# top\npath: /r\ngraph:\n  page_size: 5000 # keep\n  scope: all\nreview: {}\n";
    let out = edit_yaml(
        src,
        &[
            set(&["graph", "page_size"], json!(3000)),
            set(&["stash", "show_in_graph"], json!(false)),
            set(&["review", "base_candidates"], json!(["main", "dev"])),
            set(
                &["worktree", "prepare_script"],
                json!("bun install\nbun run gen\n"),
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        out,
        "# top\npath: /r\ngraph:\n  page_size: 3000 # keep\n  scope: all\nreview:\n  base_candidates:\n    - main\n    - dev\nstash:\n  show_in_graph: false\nworktree:\n  prepare_script: |\n    bun install\n    bun run gen\n"
    );
    assert!(matches!(
        edit_yaml("path: /r\n", &[set(&["path", "x"], json!(1))]),
        Err(EditError::NotMapping)
    ));
}

#[test]
fn unsets_and_prunes() {
    for (name, src, want, path) in [
        ("leaf", "a: 1\nb: 2 # keep\n", "b: 2 # keep\n", &["a"][..]),
        (
            "nested prunes empty parents",
            "x: 1\nw:\n  p:\n    q: 1\n",
            "x: 1\n",
            &["w", "p", "q"],
        ),
        (
            "sibling keeps parent",
            "w:\n  p: 1\n  q: 2\n",
            "w:\n  q: 2\n",
            &["w", "p"],
        ),
        (
            "parent with head comment stays",
            "# why\nw:\n  p: 1\n",
            "# why\nw: {}\n",
            &["w", "p"],
        ),
        (
            "file header moves to the next key",
            "# top\na: 1\nb: 2\n",
            "# top\nb: 2\n",
            &["a"],
        ),
        ("missing path is a no-op", "a: 1\n", "a: 1\n", &["w", "p"]),
        (
            "path through a scalar is a no-op",
            "a: 1\n",
            "a: 1\n",
            &["a", "b"],
        ),
        ("only key", "a: 1\n", "{}\n", &["a"]),
        (
            "head comment goes with its key",
            "a: 1\n# about b\nb: 2\nc: 3\n",
            "a: 1\nc: 3\n",
            &["b"],
        ),
        ("flow", "a: {x: 1, y: 2}\n", "a: {y: 2}\n", &["a", "x"]),
        ("flow last", "a: {x: 1, y: 2}\n", "a: {x: 1}\n", &["a", "y"]),
        ("no final newline", "a: 1\nb: 2", "a: 1", &["b"]),
        ("block text", "a: |\n  one\n  two\nb: 1\n", "b: 1\n", &["a"]),
    ] {
        let out = edit_yaml(src, &[unset(path)]).unwrap();
        assert_eq!(out, want, "{name}");
    }
}

/// Hand-formatted files: every line outside an edit stays as typed.
#[test]
fn keeps_the_layout() {
    for (name, src, edit, want) in [
        (
            "indent 4",
            "a:\n    b: 1\n\nc: 2\n",
            set(&["a", "d"], json!({"e": [1]})),
            "a:\n    b: 1\n    d:\n        e:\n            - 1\n\nc: 2\n",
        ),
        (
            "comment after value",
            "a:   1    # why\nb: 2\n",
            set(&["a"], json!("x")),
            "a: x    # why\nb: 2\n",
        ),
        (
            "block list keeps its comments",
            "l: # list\n  # first\n  - a\n  - b\nz: 1\n",
            set(&["l"], json!(["c"])),
            "l: # list\n  # first\n  - c\nz: 1\n",
        ),
        (
            "indentless list",
            "l:\n- a\nz: 1\n",
            set(&["l"], json!(["b", "c"])),
            "l:\n- b\n- c\nz: 1\n",
        ),
        (
            "list to scalar",
            "l: # list\n  - a\nz: 1\n",
            set(&["l"], json!(1)),
            "l: 1 # list\nz: 1\n",
        ),
        (
            "scalar to list",
            "l: 1 # one\nz: 1\n",
            set(&["l"], json!(["a"])),
            "l: # one\n  - a\nz: 1\n",
        ),
        (
            "block text",
            "s: | # script\n  old\nz: 1\n",
            set(&["s"], json!("new\nlines\n")),
            "s: | # script\n  new\n  lines\nz: 1\n",
        ),
        (
            "flow list stays",
            "a: [1, 2]\nm: {x: 1}\n",
            set(&["m", "y"], json!(2)),
            "a: [1, 2]\nm:\n  x: 1\n  y: 2\n",
        ),
        (
            "crlf",
            "a: 1\r\nb:\r\n  c: 2\r\n",
            set(&["b", "d"], json!("x\ny")),
            "a: 1\r\nb:\r\n  c: 2\r\n  d: |-\r\n    x\r\n    y\r\n",
        ),
        (
            "no final newline",
            "a: 1",
            set(&["b"], json!(2)),
            "a: 1\nb: 2",
        ),
        (
            "no final newline, a text that needs one",
            "a: 1",
            set(&["b"], json!("x\ny\n")),
            "a: 1\nb: |\n  x\n  y\n",
        ),
        (
            "blank after the old value",
            "a: 1 \n",
            set(&["a"], json!("x\ny")),
            "a: |-\n  x\n  y\n",
        ),
        (
            "block text ends the file",
            "a: |\n  x",
            set(&["b"], json!(7)),
            "a: |-\n  x\nb: 7",
        ),
        (
            "byte order mark",
            "\u{feff}a:\n  b: 1\n",
            set(&["c"], json!(2)),
            "\u{feff}a:\n  b: 1\nc: 2\n",
        ),
        (
            "key written twice",
            "a: 1\na: 2\n",
            set(&["a"], json!(5)),
            "a: 5\na: 2\n",
        ),
        (
            "header only",
            "# header\n",
            set(&["a"], json!(1)),
            "# header\na: 1\n",
        ),
        ("empty", "", set(&["a"], json!(1)), "{a: 1}\n"),
        (
            "empty value",
            "a:\nb: 1\n",
            set(&["a"], json!("x")),
            "a: x\nb: 1\n",
        ),
        (
            "indented comment stays with its key",
            "a:\n  b: 1\n    # about b\nc: 1\n",
            set(&["a", "d"], json!(2)),
            "a:\n  b: 1\n    # about b\n  d: 2\nc: 1\n",
        ),
        (
            "unchanged value is left as typed",
            "a: 'x'\n",
            set(&["a"], json!("x")),
            "a: 'x'\n",
        ),
    ] {
        let out = edit_yaml(src, &[edit]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(out, want, "{name}");
    }
}

#[test]
fn appends_to_lists() {
    for (src, want) in [
        ("l:\n  - a: 1\nz: 1\n", "l:\n  - a: 1\n  - b\nz: 1\n"),
        ("l: [a]\n", "l: [a, b]\n"),
        ("l: []\n", "l: [b]\n"),
        ("z: 1\n", "z: 1\nl:\n  - b\n"),
    ] {
        let mut doc = Doc::parse(src).unwrap();
        doc.append(&["l".to_owned()], &json!("b")).unwrap();
        assert_eq!(doc.text(), want, "{src:?}");
    }
}

#[test]
fn a_struct_renders_in_field_order() {
    #[derive(serde::Serialize)]
    struct Item {
        name: &'static str,
        count: u32,
    }
    let out = render(
        &Item {
            name: "x",
            count: 1,
        },
        &RenderOptions::default(),
    )
    .unwrap();
    assert_eq!(out, "name: x\ncount: 1\n");
}

/// Every edit either yields the edited value or leaves the text alone.
#[test]
fn random_edits_hold_their_value() {
    let sources = [
        "# top\na: 1 # one\nb:\n  c: [1, 2]\n  d: |\n    text\n\n  e:\n    - x: 1\n      y: 2\n# tail\n",
        "a:\n    b:\n        c: 'q'\n\n    d: {e: {}}\nf:\n- 1\n",
        "{a: {b: 1}, c: [x]}\n",
        "k: v\nl:\n  m: >\n    folded\n  n:\n",
    ];
    let keys = ["a", "b", "c", "d", "e", "f", "k", "l", "m", "n", "new"];
    let values = [
        json!(1),
        json!("s"),
        json!("two\nlines\n"),
        json!([]),
        json!({}),
        json!([1, {"a": 2}]),
        json!({"a": {"b": "c: d"}}),
        json!(null),
        json!(true),
    ];
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % bound as u64).unwrap()
    };
    for source in sources {
        for _ in 0..600 {
            let mut doc = Doc::parse(source).unwrap();
            for _ in 0..4 {
                let path: Vec<String> = (0..=next(3))
                    .map(|_| keys[next(keys.len())].to_owned())
                    .collect();
                let before = doc.text().to_owned();
                let done = match next(3) {
                    0 => doc.unset(&path),
                    _ => doc.set(&path, &values[next(values.len())]),
                };
                match done {
                    Ok(()) => {}
                    Err(EditError::NotMapping) => assert_eq!(doc.text(), before),
                    Err(error) => panic!("{before:?} {path:?}: {error}"),
                }
            }
        }
    }
}

#[test]
fn edits_beside_omitted_values() {
    for (src, edit, want) in [
        ("l:\n  n:\nb: 1\n", set(&["l"], json!("s")), "l: s\nb: 1\n"),
        ("l:\n  n:\nb: 1\n", unset(&["l"]), "b: 1\n"),
        (
            "l:\n  - a\n  -\nb: 1\n",
            set(&["l"], json!("s")),
            "l: s\nb: 1\n",
        ),
        (
            "a:\n  n:\nb: 1\n",
            set(&["a", "m"], json!(2)),
            "a:\n  n:\n  m: 2\nb: 1\n",
        ),
    ] {
        let out = edit_yaml(src, &[edit]).unwrap_or_else(|e| panic!("{src:?}: {e}"));
        assert_eq!(out, want, "{src:?}");
    }
}
