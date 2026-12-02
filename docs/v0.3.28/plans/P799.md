# P799: remove changelog-style comment bloat

Owner request 2026-12-02, from the feature removal audit (private artifact
https://claude.ai/artifact/UZak3BgNsrA8xchMWK1oka, item "Cross-cutting: changelog-style comment
bloat (no functionality lost)"). Comment-only phase: no code, string, test title, file name or
behaviour changes. Measured on `chapter/v0.3.28` at dc838c307 (code tree identical to ae69fa8e3;
only plan docs differ).

## Position and base

- Runs after P797 lands (P797 rewrites `studio/beautify.ts`, `rawTree.ts`, `ejson.ts`; P796 touches
  review and file views). Start only when P796 and P797 are committed on `chapter/v0.3.28` and no
  other phase, review fixer or stream is running on it. The pass touches ~1,800 files; anything
  concurrent conflicts.
- BASE = `chapter/v0.3.28` HEAD at start. Orchestrator writes it into this file's Result before
  spawning streams. Every proof below runs against BASE.

## Measurement

Comments extracted with real tokenizers (Go `go/scanner`, TypeScript compiler comment ranges, Vue
script blocks plus template `<!-- -->`, `#` lines for shell/YAML, `/* */` for CSS) over tracked
files minus `docs/`, generated code, `.d.ts`. 76,422 comment tokens, 85,373 comment lines.

Per pattern (comment tokens, one Go/TS `//` line is one token):

| Pattern | Hits |
|---|---|
| phase ids `P\d{2,3}`, `C\d`, `M\d` (+ `Part n`) | 2,902 |
| decision ids `D\d+` | 2,318 |
| section marks `§` | 1,352 |
| `used to` | 481 |
| `no longer` | 315 |
| review round / `finding` | 305 |
| `Kira Studio` | 160 |
| `chapter`, `v0.x.y` | 131 |
| `moved to/from/out/into/here` | 99 |
| `previously`, `formerly` | 62 |
| `iter2`, `iteration n` | 58 |
| `Real-interaction` | 20 |
| `re-exported` | 19 |
| `was ... now` | 17 |
| `Wave n`, `Stream A-C` | 15 |
| audit `H\d` | 13 |

Comment groups (adjacent `//` lines merged) matching the detector set below: 6,088 groups, 19,382
lines, 1,807 files. Comments naming a file that no longer exists (`DataGrid.vue`, TS adapter
`read.ts`, `sql-text.ts`, `sql-split.ts`, `data-ops.ts`, …): ~800 refs, 170 distinct names.

Per area (hit-group lines / files):

| Area | Lines | Files |
|---|---|---|
| `apps/kira-space/internal` (Go) | 6,736 | 717 |
| `apps/kira-space/frontend` | 3,886 | 297 |
| `apps/kira-space/tests/ui` | 2,156 | 185 |
| `packages/git-ui` | 1,798 | 84 |
| `internal` (root Go) | 1,028 | 111 |
| `scripts` | 786 | 40 |
| `packages/shared` | 540 | 46 |
| `packages/workbench` | 522 | 75 |
| `apps/kira-space/tests/unit` | 454 | 54 |
| `packages/git-core` / `api-core` / `git-ipc` / `theme` | 340 / 312 / 246 / 128 | 29 / 23 / 5 / 33 |
| rest (`tests/ipc`, `perf`, `visual`, `claude`, `.github`, `site`, `.githooks`, root configs) | ~420 | ~80 |

Worst 30 files (hit-group lines / all comment lines / file lines): `SlickGridHost.vue` 346/943/2,793,
`scripts/check-theme-classes.sh` 238/275/825, `git-ui CommitGrid.vue` 236/536/1,275,
`git-ipc contract.ts` 208/604/1,877, `kiraSlickGrid.ts` 166/303/706, `git-ui App.vue` 157/498/1,856,
`tests/ui/studio/cell-editor.spec.ts` 123/298, `data-view.spec.ts` 119/231, `slick-grid.spec.ts`
116/378, `interaction.spec.ts` 114/246, `tree.spec.ts` 106/227, `console/state.ts` 97/210,
`autocomplete.spec.ts` 96/172, `api-ui-consistency.spec.ts` 85/169, `adapters/errors.go` 83/236,
`scripts/verify-packaging.sh` 82/96, `ConsoleSlickGrid.vue` 78/222, `shared/page/columns.ts` 78/195,
`api-core http/substitute.ts` 77/161, `git-ui state/ops.ts` 76/329, `adapters/sqltext.go` 72/139,
`connections/service.go` 68/217, `gitrpc/wire.go` 68/233, `localauth/evaluate_darwin.go` 67/74,
`tests/ui/studio/leaks.spec.ts` 67/84, `git-ui lib/columns.ts` 67/149, `grpcclient/descriptors.go`
66/144, `tests/ui/studio/budgets.spec.ts` 66/226, `gitclient/runner.go` 64/255,
`gitsession/remote.go` 64/169.

### Against the audit

| Measure | Audit | This plan |
|---|---|---|
| studio comment lines / file lines | 10,281 / 77,928 (13%) | 10,096 / 70,985 (14%; denominator only counts files holding a comment) |
| studio comments citing plan ids | 924 | 965 (also counts `D`, `F`, `W` ids) |
| `SlickGridHost.vue` | 930 / 2,793 | 943 / 2,793 |
| `kiraSlickGrid.ts` | 302 | 303 |
| `ConsoleSlickGrid.vue` | 218 | 222 |
| `console/state.ts` | 204 | 210 |
| `scrollTrace.ts` | 130 | 130 |
| lines removed | 4,000 to 6,000 | 5,000 to 8,000 repo-wide (studio ~1,500 to 2,000) |

Small deltas: block comments counted by span, P790-P795 landed since the audit. The marker
detectors find only 346 of `SlickGridHost.vue`'s 943 comment lines: the rest is unmarked narration
restating code. Hence the tier-2 full review below.

### Classification (random sample, 90 hit groups, read by hand)

- ~50% tag only: text states a real why; drop the id (`P24 D7: Cmd+F toggling the toolbar off
  unmounts this component without calling close() — the toggle must reset here too.` keeps
  everything after the colon).
- ~26% history hiding a why: long narration (`used to`, `finding 1 (round 2)`, `Real-interaction
  fix (reported bug — …)`, `P43 iter2 F25/D34, corrected P43 iter3 F40: …`) around one constraint.
  Rewrite to a present-tense why of one or two lines.
- ~17% pure history: delete (`P119: the update-availability checker and its detached installer.`,
  `P108 F10: was fire-and-forget with no .catch — …` above code that now has `.catch`, `Ported from
  tests/e2e/tooltips.spec.ts (P57 D16) …`, `formerly Kira Studio's own table`).
- ~7% legit, detector false positive (`deleteStaleItems deletes rows no longer in the file`,
  `the shifted instant no longer matches the cron`, `H2` the database). Leave.

## Detection regex set

Run over comment text only (`rg` hits in strings are not this phase's). Case-sensitive unless noted.

- R1 phase: `\b(?:P\d{2,4}[a-z]?|C\d{1,2}|M\d{1,2})(?:\s+Part\s+\d+)?\b`. Leave: `P256`/`P384`/`P521` curves, `P50`/`P90`/`P99` percentiles in perf code, `C0`/`C1` control chars, `M1`/`M2` Apple chips.
- R2 section: `§`. Leave: `docs/PACKAGING.md §7`, `docs/ARCHITECTURE.md` and `DEV_ENVIRONMENT.md` sections: living docs, keep.
- R3 decision/finding/item: `\b(?:D\d{1,2}[a-z]?|F\d{1,2}|H\d{1,2}|W\d{1,2}|T\d-\d|I2-\d+|S\d|A\d)\b`, `\bitem \d+\b`. Leave: `F1`-`F12` keys, `H1`-`H6` headings, `H2` database, guard ids `G\d`, `N\d`, `U\d` (live guards, keep), test scenario numbers that test titles reuse.
- R4 review: `(?i)\bround[- ]\d\b|\breview (?:round|finding)s?\b|\bfinding\s*#?\d|\bdogfooding\b|\breported bug\b|\bbug fix\b|Real-interaction`. Leave: `round trip`, `round-trip`, `rounding` (regex needs the digit).
- R5 iteration/stream: `\biter\d|\biteration \d|\bWave \d\b|\bStream [A-C]\b`. Leave: `Stream` as a type name (`StreamRowsTable`, `Stream("engine")`): regex needs `Stream ` + capital letter alone.
- R6 chapter: `(?i)\bthis chapter\b|\bchapter\b|\bv0\.\d+\.\d+\b`. Leave: dependency versions (`js-beautify 2.0.3`, Postman `v2.1`), `scripts/install.sh` release-line logic naming real releases.
- R7 moved: `(?i)\bmoved (?:to|from|out|into|here|over)\b|\bre-?exported\b`. Leave: runtime moves (`tabs moved here since its last pull`, a row that `moves to the right place`).
- R8 change narrative: `(?i)\bno longer\b|\bpreviously\b|\bformerly\b|\bused to (?:be|carry|build|spawn|check|call|keep|have|live|read|write|return|throw|commit|close|drop|show)\b|\bwas\b[^.]{0,80}\bnow\b|\ban earlier version\b|\bthe old\b|\bpre-(?:C|P|M)\d`. Leave: runtime state (`a ref that no longer exists`, `previously-armed callback`, `whichever document rendered previously`).
- R9 dead pointers: `\bports? [\w./-]+\.ts\b|\bported from\b`, any `name.(ts|go|vue)` not in `git ls-files` basenames. Leave: names of live files.
- R10 old second app: `Kira Studio`. Leave: runtime strings, module path `kira-studio`, bundle id, macOS prompt text quoted from a string.

R1 alone is the guard (N20, below). R2-R10 are review aids only.

## Rules

1. Tag-only: delete the id and its punctuation (`P115 H9:`, `(P246)`, `(§4.4, D20)`, `P43 iter2
   D24:`, `C7 D7:` in a banner). Fix the sentence's capital and grammar. Keep the rest verbatim.
2. History hiding a why: rewrite as present tense, one or two lines, WORKING_AGREEMENT terse style.
   Keep the constraint, the failure it prevents, the workaround. Drop who found it, when, which
   round, what the code was before, which file it came from.
3. Pure history: delete the whole comment. This covers: what changed and why it changed, review
   provenance, `moved to X, re-exported so importers keep working`, `ported from <deleted file>`,
   pointers to `docs/v*/plans/*`, deleted SPEC rows, `docs/HISTORY.md` section marks, `Stream A's own
   file`, and comments restating the code below.
4. Doc comment on an exported Go identifier: keep the `Name …` first sentence when it adds anything
   beyond the name; drop trailing history. Delete a doc comment that only says `X is Y's request
   (P286)` style restatement only when the remaining text restates the name.
5. Banners (`// ---- C7 D7: the coalescing search-results push channel ----`): keep the title, drop
   ids. Delete a banner that holds only ids (`// pairFacts (§0.7, §4.3)` keeps `// pairFacts`).
6. Test comments: describe the scenario and what it guards, not the phase or finding that added it.
   Keep scenario numbers that test titles or other comments in the file reuse.
7. `file:line` pointers inside a comment you rewrite: drop the line number, keep file or symbol. Do
   not chase line pointers in untouched comments.
8. Tier 1, every file: fix every comment group with an R1-R10 hit; leave hit-free comments alone.
   Tier 2, listed dense files: review every comment, delete or shorten those that restate code or
   narrate history even without a marker.
9. Never touch: anything outside comments (strings, test titles, identifiers, whitespace inside
   code lines), comment text listed under "Untouchable", files listed under "Out of scope".
10. When unsure whether a comment carries a real constraint, keep it (rule 1 or 2). A deleted why
    costs more than a kept line.

### Untouchable comment text (consumed by tools)

- Go: `//go:build`, `//go:embed`, `//go:generate`, `//go:linkname`, any `//go:`, `//line`,
  `//export`, `//extern`, `//nolint…` lines (whole line, explanation included), the cgo preamble
  (the comment right before `import "C"`: C code and C comments in `evaluate_darwin.go`,
  `imageclip*_darwin.go`, `registry_darwin.go`, `internal/metrics/*_darwin.go`), the `Code
  generated … DO NOT EDIT` header. No `// Output:` example or `// Deprecated:` exists; leave any
  found.
- TS/Vue/JS: `@ts-expect-error`, `@ts-ignore`, `@ts-nocheck`, `@ts-check`, `/// <reference`,
  `/*#__PURE__*/` and `@__PURE__` (37 files, tree-shaking), `@__NO_SIDE_EFFECTS__`, `@vite-ignore`,
  `@license`, `@preserve`, `/*!` legal comments, `c8`/`istanbul`/`v8 ignore`, `@vitest-environment`.
  `biome-ignore <rule>:` and `eslint-disable` keep their directive; the reason after the colon may
  lose an id but never become empty.
- JSDoc type tags in `.js` files (`@type`, `@param {…}`, `@typedef`, `@returns {…}`).
- Shell: `#!`, `# shellcheck …` directives.

Comment text read at runtime or by checks, verified: `checkprompts` parses Go with mode 0 (no
comments) and only scans raw text for copies of prompt defaults (removal cannot add a hit);
`scripts/copy/sourceRules.ts` skips comments; `internal/conventiontest`, `execcmd/registry_test.go`,
`flows/coverage` parse with mode 0; `mock-runtime-bindings.spec.ts` matches `$Call.ByName` only;
`go-ts-vocabulary-parity.spec.ts` reads a Go map literal body by regex (removing comments cannot add
a match). No `jsonschema` comment extraction (`AddGoComments`), no `go/doc` use. Wails bindings copy Go
doc comments into generated JSDoc: gitignored, rebuilt per build, no runtime effect. MCP
descriptions, prompts and i18n are string data (`llmprompts`, `en.json`), not comments.

### Out of scope (files)

`docs/**`, `site/src/content/**`, `.claude/**`; generated code (`apps/kira-space/internal/gitwire/`,
`apps/kira-space/internal/page/wire/`, `internal/kiraschema/kiraschema_gen.go`,
`packages/shared/protocol/wire/**`, `packages/shared/protocol/wire.ts`, `packages/git-ipc/src/generated/**`,
any file with `Code generated`/`DO NOT EDIT`/`automatically generated` in its first 5 lines); their
sources `*.fbs`, `*.proto`; captured IPC fixtures `apps/kira-space/tests/ipc/*/*.fixture.ts` (header
comes from a string in `ipcfixture/write.go`); `testdata/**`; `*.sql` (migrations, embedded);
`go:embed` targets (`jsengine/freeze.js`, `harness/opencode/hooks/plugin.js`, `*_intro.md`,
`*.schema.json`); shadcn-vue registry files `packages/theme/src/components/ui/**`; `*.md`,
`*.json` without comments, `node_modules`, `dist`, `bindings`.

String literals carrying ids stay (166 TS test titles such as `'Go/TS tab-kind vocabulary parity
(P103 Part 2 §5.1)'`, the `ipcfixture/write.go` fixture header string): changing them is a code
change. See Q2.

## Streams

Three streams, own worktree each, off BASE. Ownership is by path, disjoint, no shared file. No
ordering dependency: comments in one file never constrain another file. Landing: rebase each onto
`chapter/v0.3.28` in any order; any conflict means a stream touched a file it does not own: stop.

| Stream | Owns | Hit lines / files | Tier-2 files (all comment lines) |
|---|---|---|---|
| A Go app | every file under `apps/kira-space/` except `frontend/**` and `tests/**` (internal Go, root `*.go`, Playwright configs, tsconfigs, `cmd/`, `tools/`, `Taskfile.yml`) | 6,736 / ~720 | 26 / 3,669 |
| B frontend | `apps/kira-space/frontend/**`, `packages/git-ui/**`, `packages/workbench/**`, `packages/theme/**`, `packages/docker-ui/**` | 6,334 / ~490 | 30 / 5,819 |
| C rest | `apps/kira-space/tests/**` (TS and Go), `internal/**`, `packages/shared/**`, `packages/git-core/**`, `packages/git-ipc/**`, `packages/api-core/**`, `packages/db-fixtures/**`, `scripts/**`, `site/**` (not `src/content`), `.github/**`, `.githooks/**`, root `knip.json`, `biome.json`, `tsconfig.json`, `.golangci.yml` | ~6,200 / ~640 | 17 / 2,432 |

Estimated net lines removed: A 2,000-3,000, B 2,000-3,000, C 1,500-2,500.

Tier-2 files (full comment review), in order:

- A: `internal/gitclient/runner.go`, `internal/adapters/errors.go`, `internal/gitrpc/wire.go`,
  `internal/ipcfixture/frozen.go`, `internal/gitsession/ops.go`, `internal/apivars/resolve.go`,
  `internal/mask/mask.go`, `internal/bridge/grpc.go`, `internal/gitsession/entry.go`,
  `internal/dbmcp/server.go`, `internal/adapterhost/router.go`, `internal/gitsession/conn.go`,
  `internal/grpcclient/descriptors.go`, `internal/adapters/mysqlfamily/client.go`,
  `internal/gitsession/registry.go`, `internal/gitclient/catfile/session.go`,
  `internal/adapters/postgres/client.go`, `internal/gitsession/walk.go`, `internal/datagrip/jdbc.go`,
  `internal/filehandlers/registry_darwin.go` (Go side only), `internal/gitclient/porcelain/log.go`,
  `internal/adapters/adapter.go`, `internal/gitclient/repo.go`, `internal/mcpauth/token.go`,
  `internal/bridge/http.go`, `internal/gitpreflight/worktree.go` (all under `apps/kira-space/`).
- B, audit's five first: `studio/views/grid/SlickGridHost.vue`,
  `studio/views/shared/slick/kiraSlickGrid.ts`, `studio/views/console/ConsoleSlickGrid.vue`,
  `studio/views/console/state.ts`, `studio/views/shared/slick/scrollTrace.ts`; then
  `git-ui/src/components/CommitGrid.vue`, `git-ui/src/App.vue`, `git-ui/src/state/ops.ts`,
  `git-ui/src/state/graphView.ts`, `studio/views/shared/page/columns.ts`,
  `git-ui/src/state/changeRequests.ts`, `git-ui/src/state/search.ts`, `git-ui/src/lib/columns.ts`,
  `git-ui/src/graph/rowSvg.ts`, `studio/api/state/variables.ts`, `src/repo/git/hostHandlers.ts`,
  `studio/views/shared/slick/dataSource.ts`, `studio/views/shared/document/rows.ts`,
  `git-ui/src/graph/layoutStore.ts`, `studio/api/state/variableCompletion.ts`,
  `studio/views/shared/fields/FieldRowsTable.vue`, `git-ui/src/lib/refBadges.ts`,
  `workbench/src/editor/monacoTheme.ts`, `studio/theme/icons.ts`, `git-ui/src/state/viewState.ts`,
  `git-ui/src/lib/rowMenuModel.ts`, `git-ui/src/components/SearchBox.vue`,
  `studio/views/shared/page/scan.ts`, `studio/views/browse/state.ts`,
  `git-ui/src/components/review/ReviewCommitRow.vue` (`studio/` = `apps/kira-space/frontend/src/studio/`).
- C: `packages/git-ipc/src/contract.ts`, `scripts/check-theme-classes.sh`,
  `internal/metrics/sampler.go`, `packages/api-core/src/http/substitute.ts`,
  `packages/shared/domain/http.ts`, `packages/shared/domain/mask.ts`, `internal/shell/closeflush.go`,
  `packages/shared/domain/connection.ts`, `packages/git-core/src/graph/types.ts`,
  `internal/fileservice/fileservice.go`, `apps/kira-space/tests/ui/studio/support/measure.ts`,
  `internal/sqlitex/sqlitex.go`, `packages/shared/protocol/events.ts`,
  `packages/shared/domain/sqlLex.ts`, `internal/harness/opencode/facts.go`,
  `internal/metrics/probe_darwin.go` (Go side only), `internal/shell/window.go`.

### Commit plan (one commit per batch, `refactor: drop history comments in <area>`)

- A: A1 `internal/adapters/**`, `adapterhost`, `queryplan`; A2 `gitclient`, `gitsession`, `gitrpc`,
  `gitreview`, `githost`, `gitcred`, `gitaskpass`, `gitprepare`, `gitpreflight`; A3 `bridge`,
  `appwire`, `appshell`, `connections`, `apivars`, `mask`, `dbmcp`, `mcpauth`, `grpcclient`,
  `httpclient`, `postman`; A4 `ade`, `adeflow`, `proof`, `execcmd`, `taskfiles`, agent packages;
  A5 `storage/**`, `tree`, `page` (non-wire), `ipcfixture`, every other `internal/` package, root files of
  `apps/kira-space/` (Go, `playwright*.config.ts`, `tsconfig*.json`, `Taskfile.yml`), `cmd`, `tools`; A6 `flows/**`, `flowharness/**`. Tier-2 files go in their area's
  batch, done first inside it.
- B: B1 the audit's five; B2 rest of `frontend/src/studio/**`; B3 rest of `frontend/**` (incl.
  `mobile`, `wails/runtime.js`, CSS); B4 `packages/git-ui`; B5 `packages/workbench`,
  `packages/theme`, `packages/docker-ui`.
- C: C1 `packages/shared`, `git-ipc`, `git-core`, `api-core`, `db-fixtures`; C2 root `internal/**`;
  C3 `apps/kira-space/tests/ui/**`; C4 rest of `apps/kira-space/tests/**`; C5 `scripts/**`, `site`,
  `.github`, `.githooks`, root configs.

A batch over ~80 files splits by subdirectory. Progress lives in git: a stream resumes from its
last commit; `git diff --name-only BASE` lists what it has done.

## Proof of no functionality change

Three throwaway scripts (copy into the worktree's scratchpad, never commit). Run each at batch end
and at stream end, against BASE. All three were tested on sample edits: comment-only edits pass;
a negated Go return, a changed TS call, a template attribute, a JSONC value and a shell line each
fail.

1. `gotok BASE` (Go): every changed `.go` file has the same non-comment token stream (go/scanner,
   auto and explicit semicolons equal), the same directive comments in the same order, the same cgo
   preamble. Build: `cd <scratch>/gotok && go mod init gotok && go build -o ../gotok.bin .`, run
   from repo root.
2. `bun p798-proof.ts BASE` (everything else): TS/JS by TypeScript printer with `removeComments`
   (AST equality modulo comments), Vue by script printer + `compileTemplate` prod output (template
   comments compiled out) + style text minus comments, Astro frontmatter + markup minus HTML
   comments, CSS minus comments, JSONC by `parseConfigFileTextToJson`, YAML by `Bun.YAML.parse`,
   shell by non-comment lines. Plus a per-file count of tool-read comments (list above) equal before
   and after. Fails on any added, deleted or renamed file, or a file type it has no rule for.
3. `python3 -I hunks.py BASE`: every `git diff -U0` hunk is comment lines, blank lines, or
   trailing-comment edits with an unchanged code prefix. Lists the rest; continuation lines of a
   multi-line block comment show up here: review them by eye, scripts 1 and 2 are binding.

### gotok/main.go

```go
// Command gotok proves changed Go files differ from BASE in comments only: same non-comment token
// stream, same directive comments, same cgo preamble. Usage (repo root): gotok <BASE>
package main

import (
	"fmt"
	"go/scanner"
	"go/token"
	"os"
	"os/exec"
	"regexp"
	"strings"
)

var directive = regexp.MustCompile(`^//(go:|line |export |extern |nolint)|^//\s*nolint`)

type summary struct {
	tokens     []string
	directives []string
	preamble   string
}

func scan(src []byte) (summary, error) {
	var s summary
	var errs scanner.ErrorList
	fs := token.NewFileSet()
	f := fs.AddFile("x.go", -1, len(src))
	var sc scanner.Scanner
	sc.Init(f, src, func(p token.Position, msg string) { errs.Add(p, msg) }, scanner.ScanComments)
	lastComment := ""
	for {
		_, tok, lit := sc.Scan()
		if tok == token.EOF {
			break
		}
		switch {
		case tok == token.COMMENT:
			if directive.MatchString(lit) {
				s.directives = append(s.directives, lit)
			}
			lastComment = lit
			continue
		case tok == token.SEMICOLON:
			lit = ";" // auto-inserted ("\n") and explicit are the same token
		case tok == token.STRING && lit == `"C"` && len(s.tokens) > 0 && s.tokens[len(s.tokens)-1] == "import":
			s.preamble = lastComment
		}
		s.tokens = append(s.tokens, tok.String()+" "+lit)
		lastComment = ""
	}
	return s, errs.Err()
}

func main() {
	base := os.Args[1]
	out, err := exec.Command("git", "diff", "--name-only", "--diff-filter=AMRD", base, "--", "*.go").Output()
	if err != nil {
		panic(err)
	}
	bad := 0
	files := strings.Fields(string(out))
	for _, file := range files {
		before, err1 := exec.Command("git", "show", base+":"+file).Output()
		after, err2 := os.ReadFile(file)
		if err1 != nil || err2 != nil {
			fmt.Fprintf(os.Stderr, "gotok: %s: added, deleted or renamed\n", file)
			bad++
			continue
		}
		b, errB := scan(before)
		a, errA := scan(after)
		switch {
		case errB != nil || errA != nil:
			fmt.Fprintf(os.Stderr, "gotok: %s: scan error %v %v\n", file, errB, errA)
		case strings.Join(b.tokens, "\n") != strings.Join(a.tokens, "\n"):
			fmt.Fprintf(os.Stderr, "gotok: %s: code differs\n", file)
		case strings.Join(b.directives, "\n") != strings.Join(a.directives, "\n"):
			fmt.Fprintf(os.Stderr, "gotok: %s: directive comment changed\n", file)
		case b.preamble != a.preamble:
			fmt.Fprintf(os.Stderr, "gotok: %s: cgo preamble changed\n", file)
		default:
			continue
		}
		bad++
	}
	fmt.Fprintf(os.Stderr, "gotok: %d files, %d problems\n", len(files), bad)
	if bad > 0 {
		os.Exit(1)
	}
}
```

### p798-proof.ts

```ts
// P799 proof: every changed file differs from BASE in comments only. Usage (repo root):
//   bun <this file> <BASE>   (exit 1 on any non-comment change)
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { YAML } from 'bun';

const root = process.cwd();
const req = (m: string) => require(join(root, 'node_modules', m));
const ts = req('typescript') as typeof import('typescript');
const sfc = req('@vue/compiler-sfc') as typeof import('@vue/compiler-sfc');

const base = process.argv[2];
if (!base) throw new Error('usage: p798-proof.ts <BASE>');
const git = (...a: string[]) => execFileSync('git', a, { encoding: 'utf8', maxBuffer: 1 << 28 });
const changed = git('diff', '--name-only', '--diff-filter=AMRD', base, '--').split('\n').filter(Boolean);

// Comment text tools read: must survive byte-identical (count per file, before == after).
const PRAGMA =
  /\/\/go:\S+.*|\/\/line .*|\/\/export \S+|\/\/extern .*|#cgo .*|\/\/\s*nolint\S*|@ts-(?:expect-error|ignore|nocheck|check)\b|biome-ignore\S*|eslint-disable\S*|\/\/\/\s*<reference[^>]*>|[#@]__(?:PURE|NO_SIDE_EFFECTS)__|@vite-ignore|webpack\w+|@jsx\w*|(?:c8|istanbul|v8) ignore\S*|@license|@preserve|\/\*!|shellcheck \S+|@ts-self-types|@vitest-environment\S*|@jest-environment\S*/g;

const print = ts.createPrinter({ removeComments: true });
const tsCode = (src: string, name: string) => {
  const kind = name.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  const sf = ts.createSourceFile(name, src, ts.ScriptTarget.Latest, false, kind);
  const diags = (sf as unknown as { parseDiagnostics: unknown[] }).parseDiagnostics;
  if (diags.length > 0) throw new Error(`${name}: parse error`);
  return print.printFile(sf);
};
const stripCss = (s: string) => s.replace(/\/\*(?!!)[\s\S]*?\*\//g, '').replace(/\s+/g, ' ').trim();
const stripHtml = (s: string) => s.replace(/<!--[\s\S]*?-->/g, '').replace(/\s+/g, ' ').trim();
const shCode = (s: string) =>
  s
    .split('\n')
    .filter((l) => !/^\s*#(?!!)/.test(l) && l.trim() !== '')
    .map((l) => l.replace(/\s+#\s[^'"`]*$/, '').trimEnd())
    .join('\n');

function vueCode(src: string, file: string): string {
  const { descriptor: d, errors } = sfc.parse(src, { filename: file });
  if (errors.length > 0) throw new Error(`${file}: SFC parse error`);
  const parts: string[] = [];
  if (d.script) parts.push(`script:${d.script.attrs.lang}`, tsCode(d.script.content, 'x.ts'));
  if (d.scriptSetup) parts.push(`setup:${d.scriptSetup.attrs.lang}`, tsCode(d.scriptSetup.content, 'x.ts'));
  if (d.template) {
    const t = sfc.compileTemplate({
      source: d.template.content,
      filename: file,
      id: 'p798',
      isProd: true,
      compilerOptions: { comments: false, whitespace: 'condense' },
    });
    if (t.errors.length > 0) throw new Error(`${file}: template compile error`);
    parts.push('template', t.code);
  }
  for (const s of d.styles) parts.push(`style:${JSON.stringify(s.attrs)}`, stripCss(s.content));
  return parts.join('\n');
}

function code(file: string, src: string): string {
  if (/\.(?:ts|tsx|mts|js|mjs)$/.test(file)) return tsCode(src, file.endsWith('x') ? 'x.tsx' : 'x.ts');
  if (file.endsWith('.vue')) return vueCode(src, file);
  if (file.endsWith('.astro')) {
    const fm = src.match(/^---\n([\s\S]*?)\n---\n/);
    return (fm ? tsCode(fm[1] ?? '', 'x.ts') : '') + stripHtml(fm ? src.slice(fm[0].length) : src);
  }
  if (file.endsWith('.css')) return stripCss(src);
  if (/\.jsonc?$/.test(file)) {
    const r = ts.parseConfigFileTextToJson(file, src);
    if (r.error) throw new Error(`${file}: JSONC parse error`);
    return JSON.stringify(r.config);
  }
  if (/\.ya?ml$/.test(file)) return JSON.stringify(YAML.parse(src));
  if (/\.sh$|^\.githooks\//.test(file)) return shCode(src);
  if (file.endsWith('.go')) return ''; // gotok covers Go
  throw new Error(`${file}: no proof rule for this file type; revert it or extend the proof`);
}

let bad = 0;
for (const file of changed) {
  let before: string;
  let after: string;
  try {
    before = git('show', `${base}:${file}`);
    after = readFileSync(join(root, file), 'utf8');
  } catch {
    console.error(`p798-proof: ${file}: added, deleted or renamed (comment-only phase forbids it)`);
    bad++;
    continue;
  }
  try {
    if (code(file, before) !== code(file, after)) {
      console.error(`p798-proof: ${file}: code differs`);
      bad++;
    }
    const pb = (before.match(PRAGMA) ?? []).sort().join('\n');
    const pa = (after.match(PRAGMA) ?? []).sort().join('\n');
    if (pb !== pa) {
      console.error(`p798-proof: ${file}: tool-read comment changed`);
      bad++;
    }
  } catch (e) {
    console.error(`p798-proof: ${(e as Error).message}`);
    bad++;
  }
}
console.error(`p798-proof: ${changed.length} files, ${bad} problems`);
process.exit(bad > 0 ? 1 : 0);
```

Shell heredocs: the shell rule treats a `#` line inside a heredoc as a comment. No stream edits a
line between `<<MARK` and `MARK`; `hunks.py` output for `.sh` files gets a by-eye heredoc check.

### hunks.py

```python
# P799 hunk check: lists every +/- line in `git diff -U0 BASE` that is not blank, not a comment line
# and not a trailing-comment edit with its code prefix unchanged. Usage (repo root): python3 -I hunks.py BASE
import re, subprocess, sys

COMMENT = re.compile(r"^\s*(//|/\*|\*|\*/|<!--|-->|#(?!!))")
# end-of-line comment after code: `code // text`, `code /* text */`, `code <!-- text -->`, sh `code # text`
TRAIL = re.compile(r"^(.*?\S)\s*(//\s.*|/\*.*\*/|<!--.*-->|\s#\s.*)$")

diff = subprocess.run(["git", "diff", "-U0", sys.argv[1], "--"], capture_output=True, text=True, check=True).stdout
file, minus, plus, odd = None, [], [], 0

def flush():
    global odd, minus, plus
    def prefix(line):
        m = TRAIL.match(line)
        return m.group(1) if m else None
    pm = [prefix(l) for l in minus if not COMMENT.match(l) and l.strip()]
    pp = [prefix(l) for l in plus if not COMMENT.match(l) and l.strip()]
    if pm != pp or None in pm:
        odd += 1
        print(f"{file}: non-comment hunk\n  - " + "\n  - ".join(minus) + "\n  + " + "\n  + ".join(plus))
    minus, plus = [], []

for line in diff.split("\n"):
    if line.startswith("+++ ") or line.startswith("--- "):
        if line.startswith("+++ "):
            file = line[6:]
        continue
    if line.startswith("@@"):
        flush()
    elif line.startswith("-"):
        minus.append(line[1:])
    elif line.startswith("+"):
        plus.append(line[1:])
flush()
print(f"hunks: {odd} non-comment hunk(s)")
sys.exit(1 if odd else 0)
```

### Checks per stream

- Per commit: pre-commit hook, normal, never `--no-verify` on a shipped commit (`biome check
  --staged`, `lint:rules` incl. `check-docs`, affected typecheck). `gofmt -l <changed .go>` empty
  (a deleted comment can leave a double blank line).
- Per batch: `gotok BASE`, `bun p798-proof.ts BASE`, `python3 -I hunks.py BASE`.
- Stream end, once: the three proofs; `go build ./...`; `go vet ./...`; `bun run lint:go`
  (golangci-lint, gofmt); `bun run lint` (biome + all `lint:rules`, `check-docs` included);
  `bun run typecheck`; `bun run lint:dead` (knip); B also `bun run build` (web + mobile);
  `bun run test:unit` (holds every spec that reads source text); `bun test
  scripts/check-conventions.spec.ts`; `go test ./internal/conventiontest/
  ./apps/kira-space/internal/execcmd/ ./apps/kira-space/internal/flows/coverage/
  ./internal/llmprompts/...` (source-parsing Go tests). No other test runs: tests are not edited
  beyond comments, and the proofs show identical code. Real `claude` tests: skipped, see Q6.
- Darwin cgo files cannot build here. `gotok` (token stream plus byte-identical preamble) is their
  proof.

## Landing and guard

1. Each stream verified (checks above, orchestrator reruns the three proofs in the stream's worktree
   and spot-reads 20 random hunks against the rules). Rebase onto `chapter/v0.3.28`, any order.
   Remove worktrees.
2. On the landed tree: the three proofs against BASE over the whole diff, `bun run lint`,
   `bun run typecheck`, `bun run lint:go`. Record numbers in Result: files changed, lines removed
   (`git diff --shortstat BASE`), remaining R1 hits in comments (target 0 outside the false-positive
   list).
3. Guard commit (one Sonnet implementer, after step 2, `feat: guard N20 against phase ids in
   comments`):
   - `scripts/check-conventions.ts`: rule `N20`, `historyCommentHits(path, source)`: a line whose
     first non-space chars open a comment (`//`, `/*`, `*`, `<!--`, and `#` in `.sh`, `.yml`,
     `.yaml`, `.githooks/*`) and that matches `\bP\d{2,4}\b` other than `P256`, `P384`, `P521`
     yields `{ rule: 'N20', path: '<file>:<line>', message: 'phase id in a comment: say why, not
     when' }`. Files: tracked `.go`, `.ts`, `.vue`, `.css`, `.astro`, `.sh`, `.yml`, `.yaml`,
     `.githooks/*` under `apps/`, `packages/`, `internal/`, `scripts/`, `site/` (not
     `site/src/content`), `.github/`, `.githooks/`, skipping the out-of-scope list above (generated,
     `testdata`, `*.fixture.ts` captures, `components/ui`). Reuse the script's existing walk and
     `SKIP_DIR`. Update its header (`N1-N7 and N8-N19` to `N8-N20`), the `Rule` union and the
     closing `(N1-N19)` message.
   - `scripts/check-conventions.spec.ts`: one `describe('N20 …')` with three asserts (hits `// P801:
     x`, ignores `// P256 curve`, ignores a non-comment line holding `'P801'`), matching the file's
     one-block-per-rule pattern; the exclusion list is the part worth pinning.
   - Cost: one pass over ~5,000 files' text, regex per line, under a second in `lint:rules`. Noise:
     zero hits on the landed tree (step 2 target), so it only fires on a new phase id. No new
     dependency.
   - Docs: `docs/ARCHITECTURE.md` line "scripts/check-conventions.ts (N1-N19)" becomes N1-N20; add
     after the N19 bullet: "Guard N20 (`scripts/check-conventions.ts`) fails on a phase id (`P<n>`)
     in a comment line of tracked Go, TS, Vue, CSS, Astro, shell and YAML sources; `P256`, `P384`,
     `P521` are curve names. A comment says why; history lives in git and `docs/history/`."
   - `docs/WORKING_AGREEMENT.md` Comments bullet: append "Never cite phase, plan section, review
     round or finding ids, and never narrate what code used to do." (Q5.)
4. Result section in SPEC: base, per-stream files and lines, proof outputs (one decisive line each),
   guard hit count, owner-question outcomes.

## Owner questions (defaults apply unless the owner says otherwise)

1. SPEC lists "Go doc comments feeding `go doc`" as out of scope. No tool reads them as data (no
   `go/doc`, no `AddGoComments`; Wails copies them into gitignored generated JSDoc). Default: doc
   comments are in scope for history removal only (rule 4: keep the `Name …` sentence and every
   why, drop ids and narration). Comment text a tool reads stays (Untouchable list).
2. Phase ids in string literals: 166 TS test titles, the `ipcfixture/write.go` fixture header.
   Default: leave; renaming tests is a code change and changes Playwright test ids.
3. Decision, finding and section ids (`D14`, `F3`, `§4.4`): their plans are deleted at chapter
   close, so they point nowhere. Default: remove all, keep `§` only for living docs
   (`ARCHITECTURE.md`, `DEV_ENVIRONMENT.md`, `PACKAGING.md`).
4. Guard N20 (phase ids only, comment lines only). Default: add. `D`/`F`/`§` ids stay unguarded:
   `F5` keys, `D3` and `H2` names make them noisy.
5. One-sentence addition to `docs/WORKING_AGREEMENT.md` Comments bullet. Default: add.
6. Real `claude` tests after comment-only edits under `internal/harness/claude` and
   `apps/kira-space/tests/claude`: default skip; `gotok` proves identical tokens, so the opt-in token
   spend proves nothing more.
7. `Kira Studio` in comments describing the former second app (160 hits; P791 removed the seam's
   code). Default: delete or rewrite those; keep runtime strings, module path and quoted UI text.

## Result
