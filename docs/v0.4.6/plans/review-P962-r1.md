# P962 review round 1: packet A1 beautify

Reviewer 1. Base `db0298eb5`, commits `603157428` and `d813e54d7`. Tier high. All findings state: open.
Paths are under `apps/kira-space-gpui/crates/` unless they start with `apps/` or `docs/`.

Counts: critical 0, important 2, minor 7, nit 2.

State after the round 1 fixer: A1-1, A1-2, A1-6, A1-7, A1-9, A1-10, A1-11 fixed. A1-8 requested from the owner (`requests-P962.md`).
A1-3 and A1-5 open: each needs the web's behaviour changed. A1-4 open: needs a decision.

Method: read in full against `apps/kira-space/frontend/src/studio/beautify.ts`, `ejson.ts`, `rawTree.ts`, `jsonc-parser` 3.3.1 and
`htmlparser2` 12.0.0. No Rust built or run. `json.rs` and `xml.rs` were transliterated to TypeScript by hand and run against the web module:
2.6 million random JSON and XML inputs, both modes, text, message key and params compared. JSON: no difference. XML: only A1-10.
So no content change beyond the web's own was found in JSON or XML. The transliteration indexes UTF-16, so byte slicing was checked by
reading: every slice starts and ends beside an ASCII byte, no panic found. "Web too" below means the web module was run on that input, or
its code read where noted.

## Important

- **A1-1** `kira-studio/src/beautify/shell.rs:216-220`. A quoted key with an escape is renamed. The raw key body, escapes included, goes
  through JSON quoting, so every `\` doubles. `{"a\"b": 1}` becomes `{"a\\\"b": 1}`: key `a"b` is now `a\"b`. `{"c\u00e9": 1}` becomes
  `{"c\\u00e9": 1}`. `{'it\'s': 1}` becomes `{"it\\'s": 1}`. Each press doubles again. `ok` is returned, so Format in a Mongo console
  (`kira-data/src/console/mongo.rs:326`), and the document edit buffer later, write a different field. Web too (`shellKeyText`), fix both.
  Go reads these escapes (`apps/kira-space/internal/adapters/mongo/literal.go`, `scanStringToken`). Double-quoted key: keep the slice.
  Single-quoted key: requote without touching existing escapes. No test holds a key with an escape.
- **A1-2** `kira-studio/src/beautify/json.rs:221-224`, `kira-studio/src/beautify/xml.rs:679-714`. Indented output has no size bound. Depth
  999 costs 1,998 spaces per line: `[` x 999, `1,` x 500,000, `]` x 999 is 1 MB in, about 1 GB out. 10 MB in is about 10 GB, and a failed
  allocation aborts the app. XML (`<a>` x 999, `<b/>` x n) holds every padded piece as its own `String` and then the joined copy, so
  twice that. Input can be a remote HTTP body. Web JSON catches the engine's string limit (`RangeError`) and refuses. Sum the output size
  from tokens or nodes first and refuse past a cap, or cap pad width.

## Minor

- **A1-3** `kira-studio/src/beautify/xml.rs:198-200`. A self-closing element inside a parent of the same name is refused: `<a><a/></a>` and
  `<div>x<div/></div>` give "mismatched close", and `is_xml` says false for valid XML. `closed(name, true)` matches the parent on the stack.
  Web too, same cause. Skip `closed` for a self-closing tag; nothing was pushed for it.
  Open: the fix changes the web too (`onclosetag`). A fix must still pop `<a / >`, which `opened` pushes.
- **A1-4** `kira-studio/src/beautify/xml.rs:686-695`. Whitespace that is content is changed, though `beautify.rs:1` says values keep their
  source text. Compact drops blank text: `<p><b>a</b> <i>b</i></p>` loses the space between words, `<a> </a>` becomes `<a></a>`. Indented
  trims and pads a leaf: `<a>  x  </a>` becomes `<a>\n  x\n</a>`, `xml:space="preserve"` and `<pre>` included. Web too, and the golden
  corpus locks it. Needs a decision before A1 lets the cell editor save the result: keep a text-only element on one line and keep blank
  text beside a non-blank sibling, or state the loss in the doc comment.
  Open, needs a decision: web behaviour kept. Decide before the cell editor (A1) saves formatted XML, since a save writes the
  changed whitespace to the database.
- **A1-5** `kira-data/src/console/mongo.rs:335`. With two or more arguments, `replace('\n', "\n  ")` also indents inside a string that holds a
  raw line break. `db.c.updateOne({a: "x<LF>y"}, {b: 1})` rewrites the value to `x<LF>  y`. `string_end` and Go both accept a raw line
  break in a string. Web too (`format.ts`, read). Render the arguments at depth 1 instead of patching text.
  Open: the fix changes the web too (`format.ts` splits the rendered text on line breaks).
- **A1-6** `kira-studio/src/beautify/json.rs:9`. Depth cap 1,000 refuses JSON the web formats: `[` x 1,001 passes there, as does depth 10,000
  (measured in bun; 20,000 fails). `scan_json` then reports it is not JSON. State the difference in `requests-P962.md` as accepted, or
  walk with an explicit stack; output size (A1-2) is the real limit.
- **A1-7** `kira-studio/src/beautify/xml.rs:208`. `rposition` over `names` is linear per close tag, and void tags stay in `names`. `<br>` x n,
  then `<!DOCTYPE a [<?q?>` and `</y>` x n and `]><a></a>`: valid, and quadratic. Transliteration: n = 5,000 134 ms, 10,000 504 ms, 20,000
  2,026 ms, so a hostile body of 1 MB costs minutes. Tags outside a DOCTYPE subset fail at the first unknown close, so ordinary input is
  linear. Skip events before `done`, or count open names in a map.
- **A1-8** `kira-studio/Cargo.toml:20`. `roxmltree` is still a dependency, but the commit removed its only use (`use roxmltree as _`).
  `cargo-shear` in `scripts/rust-check.sh:71` refuses it. `docs/architecture/gpui-ui.md:36` still names "`kira-studio` XML beautify" as
  its user, and `P962.md:156` plans XML on it. Remove the dependency and fix both lines. Declining it is right: it refuses HTML and
  keeps no source slices.
- **A1-9** Duplication, outside the diff: `kira-data/src/grid/preview.rs:39-42` and `kira-shell/src/approvals/kinds.rs:837-840` pretty print by
  `serde_json` parse and print. Numbers round to `f64`: a cell change from `{"n":0.12345678901234567891}` to `{"n":0.12345678901234567892}`
  shows two equal sides, and an approval shows a body other than the one sent. `beautify::indent_json` is now the owner. Point both at
  it, and add a `families.ts` entry for `to_string_pretty` in view crates.

## Nit

- **A1-10** `kira-studio/src/beautify/xml.rs:105`. `take` clamps `end` to the text before the "already taken" test. A comment or CDATA cut off
  inside a DOCTYPE subset that ends the text is accepted: `<!doctype a [-->"<!--]>` and `<!doctype a [<!---><![CDATA[]>`; the web refuses
  both. Output keeps every byte.
- **A1-11** `kira-studio/src/beautify/json.rs:131`. `scan_json` keeps a 24-byte token for every token only to answer valid or not. 10 MB of `1,`
  is about 10 million tokens, 240 MB, for a format check. Let `parse` take a sink.

## Checked, no finding

- Reuse: `codegraph_explore` on JSON indent and on shell or quoted-string scanners (index of `/home/user/kira-space`; `wt-plan` has none).
  No earlier lossless indenter. `sql/lex.rs` `quoted` treats a doubled quote as an escape, so it is no substitute for `string_end`.
- The scanner move left no copy in `kira-data`; `closing_paren`, `arguments` and Redis use the moved `string_end`. The narrower
  whitespace set of `skip_space` equals the web's.
- `primitives.md` row: already requested in `requests-P962.md`, open.
- Recursion is bounded: 1,000 in JSON and XML, 200 in shell literals, the Go parser's own limit.
- Security: no file, process or entity expansion; entities and DTD stay text.
