# P962 review: stream D early work (curl parser, reference scanner, collection order)

Base `b39f3793`, tip `f730fb9c`. Curl part high tier, all read in full. All findings state: open.
Paths are under `apps/kira-space-gpui/crates/` unless they start with `packages/`.

Counts: critical 0, important 0, minor 2.

Method: each function read against `packages/api-core/src/http/curl/{tokenize,flags,detect,parse}.ts`, `substitute.ts`, `headers.ts`,
`collectionDrop.ts` and the source of npm `shlex`. One web result run with `bun` (marked). Reuse: `primitives.md`, `families.ts`,
`codegraph_explore`. No Rust compiled or run. Nothing executes a pasted command, warnings have no `Debug`, no value is logged.

Behaviour matches the web except D-1: flag table (every spelling, arity, category), clusters, inline `=`, method and URL precedence, `-G` merge,
body modes, form parts, warnings and their order, reference grammar, drop zones, placement, refusals. `curl/shell.rs` agrees with `shlex`.

Vectors: `curl-cases.json` (14 tokenize, 47 parse) and `curl-g-wire.json` run whole; detect, drop and `parseReference`, `classifyReference`,
`splitTemplateSpans` cases all present. Not ported because their code is not: `resolve`, transforms, URL span cleaning
(`http-substitution.spec.ts`, `substitution.json`), and `toCurl` with its round trips (`http-curl.spec.ts`). D3 owes them.

## Minor

- **D-1** `kira-api/src/curl.rs:66,83`. `str::trim` keeps U+FEFF, JS `trim` and `\s` drop it. A command copied from a file with a BOM,
  `\u{feff}curl https://x.dev`: web detects it and imports `https://x.dev` (run). Here `looks_like_curl` is false, so the address field takes the
  raw text; the import dialog gets URL `\u{feff}curl` and a "multiple URLs" warning. Fix: `kira-studio/src/sql/split.rs:29` `is_space` is the
  exact JS rule; lift it and use it here. Same cause as C-2.
- **D-2** `kira-studio/src/api/order.rs:134`. `is_noop` scans the `moved` slice for every sibling, where the web uses a set. `placement_for` runs per
  pointer move of a drag: 3,000 of 5,000 siblings selected is up to 15 million string compares per move. Fix: pass the `set` that
  `placement_for` already holds.

## Not findings

- Two shell splitters: known, a writer merges them. They do not agree: this packet's copy is right, C's is wrong on `\u` surrogate pairs (see
  C-1 in `review-P962-c-findings.md`). Keep this one's decode and test.
- `collection_order_for` splices by hand: request for an edge-aware block move is already in `requests-P962-helper.md`, as are the
  `primitives.md` rows.
- No view calls these functions yet. Check at D2 and D3 that each export has a caller.
