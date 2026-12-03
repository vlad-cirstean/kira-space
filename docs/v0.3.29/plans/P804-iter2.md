# P804 iter2: shrink comment words

Owner direction 2026-12-03: P804 pass 1 cut comment-only lines 57,688 to 43,230 (-25%) but words only
693,234 to 589,404 (-15%). Streams also joined multi-line comments into long single lines (lines over
140 chars: 88 to 2,703; 962 over 200; longest 549), so the line count overstates the cut. Iter2 cuts
words. Budgets count words and sentences per comment, never wrapped lines. Acceptance is in words.

`plans/P804.md` stays the reference: Scope, G/S rules, R1, R3, R5, R7-R9, Never touch, Proof, Streams
(ownership by `batches.py`), Cross-stream and Landing apply unless this plan changes them. R2 (line
budget) and R6 (line ledger) are replaced by W1-W6. Comment-only phase: no code, string, test title,
file name or behaviour change. 7 streams (owner override of the 3-stream cap stands).

## Base

- BASE2 = `5f71f06bd` (chapter HEAD before this plan; holds all 7 P804 streams and guard N22). Proofs
  run against BASE2. Before spawning: `git diff --stat 5f71f06bd HEAD -- . ':!docs'` is empty.
- PRE802 = `4af2c4f99` stays the source for recovering a lost why (R8).
- `$S` = `/tmp/claude-0/-home-user-kira-space/ea76eb03-3162-5100-9920-24a358a68259/scratchpad/p804/`.
  New: `iter2-scan.py`, `iter2-check.py`, `i2-base.jsonl` (per-file stats at BASE2),
  `i2-base-g.jsonl` (every comment at BASE2). Scratchpad wiped: rebuild per Appendix A; re-measure
  BASE2 in a detached worktree (`GDUMP=$S/i2-base-g.jsonl bun $S/comment-stats.ts $S/gocomments.bin
  --json $S/i2-base.jsonl`).

BASE2 numbers (measured): words 589,404; comment-only lines 43,230; trailing 2,716. Per comment:
1-line groups 21,921 (median 13 words); 2-line groups 9,620 (median 25). Comments over the W1
ceiling: 17,015 (10,175 at 15-24 words, 6,840 over 24). Comment lines over 100 columns: 11,747.
Go exported docs over one sentence (scanner, all files): 1,511. Worklist: 3,868 files.

## Rules (W1-W6, plus P804 rules kept)

- W1 word ceiling per comment (group of adjacent comment lines, or trailing comment):
  - trailing comment: 8 words;
  - any other comment: 14 words, one sentence;
  - Go exported doc (R3): one sentence, 18 words, starting with the name; error/nil/concurrency fact
    folded into that sentence;
  - 15-24 words: only when the comment carries two separate constraints;
  - over 24 words, or a Go exported doc over one sentence: only P802 S4 kinds (package doc, wire or
    file format, grammar or state table, ASCII diagram, multi-step invariant, security model,
    upstream-bug workaround), each with a ledger entry (W6).
- W2 per-file budget: a file with 150+ comment words at BASE2 ends at 70% of its BASE2 words or less.
  A miss needs a `budget:` ledger line naming the S4 kind that holds it up.
- W3 cut before rephrase. Delete in this order: examples (`e.g.`, `such as`, lists of cases);
  restatement of adjacent code, names, types or defaults; narration (`this function`, `we`, `here`,
  `Note that`, `in order to`); hedges; a noun the symbol already names; parenthetical asides; a
  second clause repeating the first. Keep the why: constraint, invariant, failure prevented, upstream
  bug. A why that only fits in 15-24 words stays at 15-24.
- W4 merge: a two-sentence or two-line comment becomes one sentence when the why fits in 14 words.
  `A. B.` with B the reason becomes `A: B.` or `A, since B.` only when shorter.
- W5 width: no comment line over 100 columns (tab = 4). Rewrap joined lines after cutting. Exempt:
  directive lines, a line holding a URL, a single unbreakable token. Guard N23 enforces after landing.
- W6 ledger `docs/v0.3.29/plans/p804i-ledger-<x>.md` (format below): one entry per kept comment over
  24 words or multi-sentence Go exported doc, one `budget:` line per W2 miss, one line per dead-pointer
  false positive. Committed with the files it covers.
- Kept: R1 survival test first (delete beats shorten), R3, R7 terse style and no invented
  abbreviations, R8 recover before cutting, R9 complete text (N22 stays green), G2-G5, S3, S5-S8.
- Full re-pass items, every stream file, folded into the worklist:
  - R3: every Go exported doc one sentence (`iter2-scan.py <g> r3 <X>`; review counted 896 in touched
    files).
  - Twin-pointer Go docs (`tsptr`; review counted 81 pointer-only, concentrated in A4
    `storage/model` and C4 `page/builder.go`, `tree/service.go`, `ipcfixture/decode.go`): drop the
    pointer, state the contract or delete. On a `nolint` justification trim only the pointer; the
    reason stays non-empty.
  - Dead file pointers (`dead`, 284 raw): correct the name (`project/menus.ts` is `menu.ts`;
    `CodeMirrorHost.vue` is now Monaco, check the claim) or delete the pointer. Fixture names in
    test text (`c.ts`, `foo.spec.ts`) are false positives: list them in the ledger.

Example (`packages/git-ipc/src/contract.ts:41`, 37 words, two constraints):
`One command-line string, never a path or argv; empty disables it. Repo table only; Kira Space writes
it, repoSettings.set refuses it (E_READ_ONLY).` 24 words; code literals keep their backticks.

## Review findings to fix (owning stream, first commit of its first implementer)

Source: P804 quality review (`/tmp/claude-0/p804-review-findings.md`, not durable; text below binds).
Kinds: a lost why, b garbled, c fails survival test.

1. A `internal/dbmcp/approval.go:402` b: ends "...slip between." Make it "...slip between the check
   and the write."
2. A `internal/dbmcp/approval.go:99` a: ApprovalInput doc lost the stored-value rule; add "Needed
   blocks approval without it, else a typed value replaces the stored one."
3. A `internal/mask/mask.go:349` b: text reads as always false; code is `a.KeepHint && b.KeepHint`,
   same for Correlate. Say both are true only when both inputs are, so ambiguity never resolves to
   the more permissive option.
4. A `internal/adapters/postgres/mutate.go:~83` a (R8): restore "readOnly is enforced by
   RunRelationalMutate's AssertWritable, not only greyed out in the UI."
5. A `internal/adapters/s3/adapter.go:241` a: Cancel doc regains "also orders DownloadObject's
   temp-file cleanup".
6. A `internal/storage/model/settings.go:33` b: "(a force-push confirmation only one window enforces,
   an auto-fetch cadence that differs per window)".
7. C `internal/apivars/mask.go:9` a, security: Replacer masks each secret's Rendered wire text, not
   its plaintext: a pipeline (`| base64`) re-encodes it, so plaintext masking leaks it. Longest first
   so a shorter prefix cannot shadow a longer form; nil if none.
8. G `scripts/check-conventions.ts` N19 header b: limitation was inverted; restore "Heuristic: it
   cannot prove the shown control runs the same handler; the UI spec does."
9. E `packages/theme/src/wrapSelection.ts:36` a: restore both reasons, one line each: decided from
   the text around the caret, no remembered state, so paste/undo cannot confuse it; closer check
   first because a quote is its own closer.
10. B `internal/gitsession/ops.go:361` c: "G8: see runWriteArgv." is a plan id plus bare pointer;
    delete or state the contract.
11. B `internal/gitsession/remote.go:551` c: drop the "G8:" prefix.
12. B plan/probe ids, c (drop the id, keep the contract): `gitops/errors.go:81` "(G26 probe)", `:90`
    "(G25 probe M5)"; `gitops/errors_test.go:73,82,95`; `gitops/remote.go:24` "the G24 one-spawn";
    `gitpreflight/operation.go:98` "G26:"; `gitreview/store_test.go:25` "G24";
    `codeworkspace/session.go:30` "(C7)". Then grep B's files for other `\bG\d+\b`/`probe` ids.
13. G `packages/git-core/src/store/intern.ts:47` b: " *: a packed chunk" becomes "dictionary delta: a
    packed chunk".
14. G `scripts/releaseretention/main.go:3` b: `go run ./scripts/releaseretention`.
15. E `packages/workbench/src/testing/ui/perfProbe.ts:4` c: drop the `git show f59b9b4fc4b7` history
    sentence.
16. G `packages/git-core/src/preflight/types.ts:92` c: cut the "mirrors the Go type" pointer.
17. C `internal/tree/service.go:1`, B `internal/gitpreflight/pull.go:107` c: drop the dead pointers
    (`tree-service.ts`, `pull.ts`).

Paths 1-7, 10-12 and 17 drop `apps/kira-space/`. Line numbers are at the review head; find by text.

## Streams and targets

Ownership, worktree model and Cross-stream rule as P804. Setup (orchestrator): remove the pass-1
worktrees `.claude/worktrees/p804-{A..G}` and `p804-review` once `git branch --merged
chapter/v0.3.29` lists each `p804-<x>`; delete those branches. Then per stream `git worktree add
.claude/worktrees/p804i-<x> -b p804i-<x> chapter/v0.3.29`, head check, `sh
scripts/prepare-worktree.sh`. Local branches only, never pushed.

Targets in words (BASE2 per `iter2-check.py`; acceptance uses `compare.ts`). Streams P804 cut least get
the deeper cut.

| Stream | BASE2 words | Target | Cut | Worklist files | Heaviest files (words) |
|---|---|---|---|---|---|
| A Go data | 85,948 | 60,200 | -30% | 464 | `storage/repos/adetask.go` 1,470, `dbmcp/approval.go` 1,442, `dbmcp/tools.go` 1,322 |
| B Go git, ade | 90,178 | 63,100 | -30% | 405 | `ade/board.go` 1,709, `ade/runs.go` 1,681, `ade/tracker.go` 1,652 |
| C Go rest | 90,504 | 63,400 | -30% | 604 | `bridge/adewire/wire.go` 3,197, `connections/service.go` 1,504, `appwire/appwire.go` 1,278 |
| D studio front | 82,841 | 62,100 | -25% | 498 | `studio/views/grid/SlickGridHost.vue` 2,770, `views/console/state.ts` 1,221, `api/state/collections.ts` 1,174 |
| E front rest | 80,852 | 60,600 | -25% | 717 | `src/ade/v2/wire.ts` 2,369, `git-ui/src/App.vue` 1,856, `git-ui/.../CommitGrid.vue` 1,689 |
| F tests, shared | 69,010 | 55,200 | -20% | 644 | `git-ipc/src/contract.ts` 4,854, `tests/ui/studio/slick-grid.spec.ts` 1,020, `flowharness/harness.go` 990 |
| G root rest | 88,746 | 62,100 | -30% | 536 | `internal/flowtest/fakeagent/fakeagent.go` 1,413, `scripts/check-conventions.ts` 1,196, `scripts/check-theme-classes.sh` 1,159 |
| Total | 588,079 | 426,700 | -27% | 3,868 | |

Area targets (BASE2 area words from `after.jsonl`, heaviest first): studio views 38,074 to 28,500
(-25%); adapters 37,540 to 26,300 (-30%); flows 34,549 to 22,500 (-35%, pass 1 cut 0%); internal
`ade` 29,611 to 19,200 (-35%, pass 1 -4%); tests/ui 28,889 to 23,100 (-20%, pass 1 -36%); workbench
28,008 to 21,000 (-25%); git-ui 24,954 to 18,700 (-25%); frontend ade 19,486 to 14,600 (-25%);
bridge 17,751 to 12,400 (-30%); storage 15,797 to 11,100 (-30%); gitsession 15,441 to 11,600 (-25%);
dbmcp 14,273 to 10,000 (-30%); git-ipc 6,002 to 3,900 (-35%; `contract.ts` to 3,000 or less).
Estimate from the ceilings: -29% to -34%. Targets are reported, not a stop rule: a stream is done when
`iter2-check.py --final` is green, never earlier, and never deletes a real why to hit a number.

### Work order and implementers

- Worklist per stream, computed once in the fresh worktree and saved: `python3 -I $S/iter2-scan.py
  $S/i2-base-g.jsonl files <X> > $S/i2-work-<x>.txt` (words, hits, path; heaviest file first). Files
  with no comment over ceiling and no wide line are not on it.
- Findings for that stream first, then the worklist top down, so an interruption leaves the biggest
  wins landed. No batches: each fresh Sonnet implementer starts at the first worklist file not in
  `git diff --name-only 5f71f06bd -- . ':!docs'` and takes about 20,000 BASE2 words of files (4 to 5
  implementers per stream). A file is committed only when every comment in it is judged.
- Commit every ~15 files: `refactor: tighter comments, stream <X> (<main dir>)`, ledger lines in the
  same commit.

### Per file

1. Every comment, not only the flagged ones: R1 first (delete), then W3 cuts, W1 ceiling, W4 merge,
   R3 for Go exported docs, then W5 rewrap. Read the code around a comment before cutting its why;
   `codegraph_explore` when a comment names a symbol in another file.
2. A vague or truncated comment: R8 (PRE802 text) before cutting.
3. Kept over-ceiling comments, W2 misses and dead-pointer false positives go in the ledger.
4. `gofmt -w` on changed `.go`; `bunx biome format --write` on changed TS/Vue/CSS/JSON (format only).

### Per commit (in the worktree)

```sh
GDUMP=$S/g-i-<x>.jsonl bun $S/comment-stats.ts $S/gocomments.bin >/dev/null
python3 -I $S/iter2-check.py $S/g-i-<x>.jsonl <X> 5f71f06bd     # width, ledger, budget, dead: 0
python3 -I $S/n22.py $S/g-i-<x>.jsonl <X>                       # 0 hits
$S/gotok.bin 5f71f06bd && bun $S/p804-proof.ts 5f71f06bd && python3 -I $S/hunks.py 5f71f06bd
```

Then commit; the hook runs normally, never `--no-verify` on a commit that ships. Raw output where
every line counts: `rtk bypass <cmd>`; count with `grep -c` / `wc -l`.

### Ledger format

```md
# P804 iter2 ledger, Stream <X>

- apps/kira-space/internal/bridge/adewire/wire.go:12 (41 words): wire format, frame fields in order.
- packages/git-ipc/src/contract.ts budget: wire contract, one doc per setting key.

## Cross-stream

- packages/shared/domain/x.ts:40: drop the twin's restatement of y.go's why.

## False positives

- apps/kira-space/tests/unit/x.spec.ts:12 foo.spec.ts
```

### Stream end (max 3 streams at once)

`iter2-check.py ... --final` green (every worklist file finished, no unledgered over-ceiling or
wide comment); three proofs; P804 stream-end checks (build, vet, lint, typecheck, `lint:dead`,
`test:unit`, conventiontest set; D/E `bun run build`; F `tests/claude` vet; G `verify:packaging`);
`compare.ts $S/i2-base.jsonl <after>` words vs the stream target, reported.

## Landing

1. Orchestrator per finished stream: rerun proofs, `iter2-check.py --final`, `n22.py`; read 10 random
   hunks (`rtk bypass git diff 5f71f06bd -- . ':!docs'`) against W1-W6 and R1/R8; a miss goes back
   to that stream.
2. Rebase each `p804i-<x>` onto `chapter/v0.3.29` in finishing order, fast-forward. A conflict outside
   a ledger is an ownership error: stop. Then remove worktrees and branches.
3. Landed tree: proofs against BASE2; `bun run lint`, `typecheck`, `lint:go`, `go build ./...`,
   `test:unit`, `verify:packaging`; `bun scripts/check-conventions.ts` (N22 0 hits).
4. Guard N23 commit (below).
5. Quality sample, fixes, Result.

## Guard N23: comment line width

One Sonnet implementer after landing step 3, commit `feat: guard N23 against wide comment lines`.

- `scripts/check-conventions.ts`: `export function wideCommentHits(path: string, source: string):
  Hit[]` in the N21/N22 walk (same files, one read). Hit on a line `commentText` classifies as a
  comment whose width (tab = 4) is over 100, unless it holds a URL, its comment text is one token,
  or it is a directive (N22's list plus `conventions-allow`, `wails:`, `kira-install-contract`).
  `conventions-allow N23: reason` on the line or the line before skips it. Hit `{ rule: 'N23', path:
  '<file>:<line>', message: 'comment line over 100 columns: rewrap' }`. Header and `(N1-N22)` become
  `N23`; `Rule` gets `'N23'`.
- `scripts/check-conventions.spec.ts`: one `describe('N23 ...')`: hits a 101-column `//` line and a
  tab-indented Go line over 100; ignores a URL line, a single long token, a `nolint` directive.
- 0 hits expected on the landed tree; a real hit is rewrapped in the same commit (proofs rerun).
- `docs/ARCHITECTURE.md`: guard list to `(N1-N23)`; after N22: "Guard N23 fails on a comment line
  over 100 columns."

## Quality sample (after landing, short)

One Opus subagent, findings only. Sample: 6 changed files per stream (3 from the stream's 20
heaviest, 3 random), 42 files, plus every ledger `budget:` line. Check each comment change for: lost
why (R1 inverted), text now false, a kept comment failing R1, over ceiling without a ledger entry, Go
exported doc over one sentence, invented abbreviation, broken sentence, plan/probe ids. Its prompt
restates: real `codegraph_explore` calls before Read/Grep for symbol questions; `rtk bypass` for
diffs. Findings to `plans/P804-iter2-review.md`, committed before fixes. 2+ findings of kind a or b in
one stream's sample sends that stream's 20 heaviest files back for a check. One Sonnet fixer, proofs
green, findings file deleted once fixed. Orchestrator greps the reviewer's tool log for real
`codegraph_explore` calls before accepting.

## Acceptance

- Words: `compare.ts $S/i2-base.jsonl <landed>` total 442,053 or less (-25% vs BASE2 589,404).
  Report per stream and per area against the targets above.
- `iter2-check.py --final` green for all 7 streams; `iter2-scan.py width` 0 repo-wide; guard N22 and
  N23 0 hits.
- Findings 1-17 fixed (each checked by grep for the old text); R3, `tsptr`, `dead` lists empty except
  ledgered items.
- Proofs green against BASE2 on the landed tree; landing checks green.

## Result (to fill)

BASE2 and landed words per stream and area, ledger counts (over-24 kept, budget misses, false
positives), N23 hits fixed, sample findings, checks run.

## Appendix A: scripts (scratchpad, never committed)

- `iter2-scan.py <groups.jsonl> <mode> [X|batch]`: comment text = group lines minus openers/closers
  (trailing: text after ` //` or ` #`). Words = whitespace split. Sentences = count of `[.!?]`
  followed by space and a capital, backtick, quote or paren, or end. Go exported doc = group directly
  above `func|type|var|const <Upper>` (methods included). Ceilings 8/14/18 per W1. Modes: `files`
  (worklist), `ceil`, `width`, `r3`, `tsptr` (Go comment naming a `.ts`/`.vue`/`.tsx` file, "TS
  twin", "Go analogue"), `dead` (file-name token absent from `git ls-files` basenames), `words`.
  Directive lines skipped (`go:`, `nolint`, `eslint`, `biome-ignore`, `@ts-`, `shellcheck`,
  `conventions-allow`, `kira-install-contract`, `wails:`).
- `iter2-check.py <groups.jsonl> <X> <BASE2> [--final]`: finished files = diff vs BASE2 minus docs.
  Fails on a finished file's wide line, unledgered over-24 or multi-sentence Go exported doc, W2 miss
  without `budget:` line, dead pointer not under `## False positives`. `--final` also fails on any
  stream file with an over-ceiling or wide comment that is not finished. File words read from
  `i2-base-g.jsonl`.
- Proof scripts, `comment-stats.ts`, `batches.py`, `n22.py`: unchanged from P804 Appendix A; pass
  `5f71f06bd` as base.
