# P863 addendum: search and read library research

Row: `SPEC.md` P863. Owner 2026-12-09: "Ask the plan to see if there isn't any open source popular lib to
search files. Even read them from disk to show." Owner rules: full search (no ignore files, no skip list
beyond `.git`), NUL sniff skips binary, results stream, Stop cancels, efficient but simple. Coordinator
constraints: pure Go or stdlib only (no shipped executable, no CGO bindings); a library must remove more
code than it adds and be clearly better, else stdlib.

Builds on `P863-listing.md` (landed: `walkTree` on `fileservice.Walk`, `Find`, `Search` producer on the
walk, `cdba8508b`, `399d874c1`). Research only; no code in this commit.

## 1. Current path (this worktree)

- Walk: `codeworkspace.walkTree` over `fileservice.Service.Walk` (`os.Root`, sorted `readdir`, `Lstat`
  info, symlinks never entered, `.git` skipped, `SkipUnreadable`). Guard G8 keeps every file call in
  `internal/fileservice`.
- Search: `codeworkspace.Search`, producer goroutine feeds walk paths to `min(NumCPU, 8)` workers;
  `scanFile` does `Stat` (FIFO guard), `Open`, 8 KiB NUL sniff, `bufio.Scanner` lines, caps
  (`MaxSearchFileBytes` 8 MiB, 1 MiB line, 500 per file, 10,000 per run), UTF-16 columns and previews
  for Monaco. Matcher: `bytes.Index` for case-sensitive literal, stdlib RE2 otherwise.
- Read for display: `codeworkspace.ReadFileIf` via `fileservice` `Stat` + `Read` (8 MiB cap, NUL sniff).
  Already reads disk, never git. Owner's "read them from disk to show" holds today.

So the stdlib approach the coordinator names is what landed. The question is whether a library beats it.

## 2. Verification method

- Verified: latest version and date from `proxy.golang.org/<module>/@latest`; LICENSE text from the
  module zip on the proxy; API shape by reading module source (ripgo, fastwalk, coregex, go-re2,
  gocodewalker).
- Verified by measurement: matcher throughput, section 4.
- Not verified: GitHub stars (GitHub API refused in this session). Adoption notes below marked
  "recall" come from memory or search snippets.

## 3. Candidates

### (a) Content search

| Module | Licence (verified) | Latest | Kind | Verdict |
|---|---|---|---|---|
| `github.com/nijaru/ripgo` | MIT | pseudo-version 2026-09-01, no tag | package + CLI | Decline |
| `github.com/sourcegraph/zoekt` | Apache-2.0 (recall) | 2026-12-02 | indexed trigram engine | Decline |
| `github.com/google/codesearch` | BSD-3 (recall) | v1.2.0, 2020-03-29 | trigram index | Decline |
| `github.com/monochromegane/the_platinum_searcher` (pt) | MIT (recall) | v2.2.0, 2018-09-05 | CLI | Decline |
| `github.com/blevesearch/bleve/v2` | Apache-2.0 (recall) | v2.6.4, 2026-11-25 | full-text index | Decline |
| `github.com/grafana/regexp` | BSD-3 (Go licence) | pseudo-version 2026-11-25, no tag | drop-in `regexp` fork | Decline |
| `github.com/coregx/coregex` | MIT | v0.12.30, 2026-10-17, pre-1.0 | regex engine, asm | Decline |
| `github.com/wasilibs/go-re2` | MIT | v1.13.0, 2026-09-25 | RE2 via wasm (wazero) | Decline |
| `github.com/flier/gohs` (Hyperscan) | — | v1.2.3, 2024-12-01 | CGO bindings | Excluded |
| ripgrep binary via wrapper | — | — | executable | Excluded |

- ripgo: closest fit. Library-first, takes any `fs.FS` (`WithFS`), so `os.Root.FS()` would keep the
  root boundary, but `fileservice` exposes no `fs.FS` today: a new seam in G8's one gate. Defaults honour
  ignore files and hide dotfiles (`WithNoIgnore`, `WithHidden` turn that off). Results are byte offsets;
  UTF-16 columns, previews, per-file and per-run caps, NUL-on-match-line and FIFO rules stay ours. Net:
  removes about 130 lines (worker pool, matcher), adds glue plus a 5,800-line single-author module with
  no tagged release that pulls `alecthomas/kong`, `gobwas/glob`, `dlclark/regexp2` v1 (we use v2). Fails
  the bar: not fewer lines, not clearly better, young.
- zoekt, codesearch, bleve: index-based. Need an index built and kept fresh per worktree; the window
  searches live disk on demand. A mechanism far larger than the feature. codesearch is also stale.
- pt: CLI only, unmaintained since 2018.
- grafana/regexp: drop-in, maintained (Prometheus, Loki per recall), but measured +8% only on the
  default mode (section 4). Not worth a dependency.
- coregex: measured slower than stdlib in our per-line call pattern (per-call overhead), 31k lines,
  assembly, pre-1.0 API.
- go-re2: pure Go by default but embeds a 3.2 MB wasm blob (`internal/wasm/libcre2.wasm.go`) plus wazero
  in every binary; wins on complex regexes over large inputs, loses on per-line calls. Not worth the size.
- Hyperscan / ripgrep: excluded by owner rule (native artefact per OS). Hyperscan 5.5+ is also no
  longer open source (recall); Vectorscan fork is BSD but still CGO.

### (b) Directory walking

| Module | Licence (verified) | Latest | Verdict |
|---|---|---|---|
| `github.com/charlievieth/fastwalk` | MIT | v1.0.14, 2025-09-09 | Decline |
| `github.com/karrick/godirwalk` | BSD-2 (recall) | v1.17.0, 2022-05-04 | Decline |
| `github.com/saracen/walker` | MIT (recall) | v0.1.4, 2024-01-29 | Decline |
| `github.com/boyter/gocodewalker` | MIT | v1.5.1, 2025-08-26 | Decline |

- fastwalk: parallel `WalkDir`, used by fzf (search snippet), README claims about 4x on Linux. API is
  `Walk(conf, root string, fn)`: path-based, calls `os` directly. Would bypass `fileservice` and
  `os.Root` (G8 failure, loses the containment policy). The walk is not the bottleneck either: workers
  already read files in parallel while the producer walks.
- godirwalk: path-based, last release 2022. saracen/walker: path-based. gocodewalker: gitignore-first
  design, path-based `os.Open`; the owner rejected ignore handling.

### (c) Reading for display

| Module | Licence (verified) | Latest | Verdict |
|---|---|---|---|
| `golang.org/x/exp/mmap` | BSD-3 (recall) | 2026-12-06 | Decline |
| `github.com/edsrzf/mmap-go` | BSD-3 | v1.2.0, 2024-10-09 | Decline |
| `github.com/saintfish/chardet` | MIT (recall) | 2023-01-01 | Decline |
| `github.com/gabriel-vasile/mimetype` | MIT (recall) | v1.4.16, 2026-10-17 | Decline |

- mmap: the viewer copies at most 8 MiB into a JSON string for IPC, so a mapping saves nothing; a file
  truncated while mapped raises SIGBUS. `x/exp/mmap.Open` takes a path (bypasses `os.Root`). mmap-go
  takes `*os.File`, so it would fit, but buys nothing here.
- Encoding detection (chardet): not asked; non-UTF-8 text shows with replacement characters as today.
  If ever needed, `golang.org/x/text/encoding` is already a dependency. Out of scope.
- mimetype: binary detection is the owner's NUL sniff rule; a content-type library changes behaviour.
- Line indexing: Monaco indexes lines client-side. Nothing to add.

## 4. Measurement (the one question that changes the decision)

Default UI options are `caseSensitive: false` (`state/fileSearch.ts`), so a plain query compiles to
`(?i)query` and runs through stdlib RE2, not the `bytes.Index` fast path. Benchmark: 400k synthetic
source lines, about 22 MB, one core, per-line calls as `scanFile` makes them (Xeon 2.1 GHz, go1.27.4):

| Matcher | MB/s |
|---|---|
| `bytes.Index` (case-sensitive literal, today) | 909 |
| stdlib `regexp` `(?i)literal` (default mode, today) | 41 |
| stdlib `regexp` `(?i)err\w+ctx` | 35 |
| `grafana/regexp` `(?i)literal` | 45 |
| `coregex` `(?i)literal` | 17 |
| stdlib ASCII-fold prefilter, regex only on candidate lines | 497 |

At 41 MB/s per worker, 4 to 8 workers scan 160 to 330 MB/s: below warm page-cache read speed, so the
default mode is CPU-bound in the matcher. No library fixes it; a 12x stdlib prefilter does.

## 5. Recommendation: stdlib, no new dependency, plus one prefilter

Keep the landed stdlib design (fileservice walk, worker pool, NUL sniff, caps, cancel). Add one
case-insensitive literal prefilter in `apps/kira-space/internal/codeworkspace/search.go`. No change to
walk, read, wire, frontend or `fileservice`.

Rule, exact by construction (identical results to `(?i)` RE2):

- Applies when `!Regex && !WholeWord && !CaseSensitive` and the query is all ASCII. Otherwise no change.
- Per line: if every byte is below `0x80`, ASCII-lower it into the worker's scratch buffer and
  `bytes.Index` the lowered query; no hit means no match, skip the regex. A hit, or any non-ASCII byte
  in the line, runs the existing `(?i)` regex on the original line for real positions. Non-ASCII lines
  must go to the regex because Go's `(?i)` folds `k` to U+212A KELVIN SIGN and `s` to U+017F LONG S.
- Positions and previews come from the regex as today, so UTF-16 columns stay correct.

Code shape (implementer picks names):

- `regexMatcher` gains `foldLit []byte` (nil when the rule does not apply), set in `newMatcher`.
- `matchesOnLine(m, line, max, scratch *[]byte)`: for `regexMatcher` with `foldLit`, run the
  prefilter first. The scratch slice is per worker: allocate next to `buf` in the worker goroutine and
  pass it through `scanFile`.
- Estimate: search.go +25 to 30 lines, 0 removed. Test +30 to 40 lines.

Declined alternative: `errgroup.SetLimit` rewrite of the pool. The pool also drains outcomes after the
whole-run cap cancels; errgroup would not remove that code. Net zero, no gain.

## 6. Tests

- One table unit test in `search_test.go` (case folding equivalence is the hard-to-get-right rule this
  bar allows): for queries `needle`, `Kelvin`, `ss`, and lines with mixed ASCII case, a line holding
  U+212A, one holding U+017F, a non-ASCII line without a hit, assert the prefiltered matcher's
  `matchesOnLine` equals plain `(?i)` RE2 `FindAllIndex` on every line.
- Existing `TestScanFile_*` and flow `TestTaskFiles`, `TestTaskFilesEnv` search checks rerun unchanged
  (default-mode `needle` search goes through the prefilter end to end).
- No benchmark committed: the number above answers the question; a perf probe would assert nothing.

## 7. Docs

- `docs/architecture/git.md` search line: one clause, "case-insensitive ASCII literal queries
  prefilter lines with `bytes.Index` before RE2". No new architecture section.
- No site change (behaviour identical).

## 8. Gates

`go test ./internal/codeworkspace/... ./internal/flows/adeflow/...` (from `apps/kira-space`), `go vet`,
`bun run lint:go`, `bun run lint:dup`. `bun run lint:licenses`, `bun run lint:deps`, `bun run audit:go`:
expect no change (`go.mod`/`go.sum` untouched); run once to confirm. Real `claude` tests: not needed.

## 9. Risks

- Correctness of folding: covered by the rule (ASCII-only lines, ASCII-only query) and the table test.
- Gain is CPU only; a cold-cache search over a large `node_modules` stays disk-bound. Stop and the
  10,000-match cap still bound it.
- Regex mode, whole-word mode and non-ASCII queries keep stdlib RE2 speed (about 35 to 41 MB/s per
  worker). Accepted: rarer modes, and no pure-Go engine measured faster in our call pattern.
