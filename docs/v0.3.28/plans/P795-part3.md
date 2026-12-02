# P795 Part 3: exec card reading flow

Base: `cf7d688f9` (chapter/v0.3.28, P795 Part 2 closed). Spec row: `SPEC.md` P795 Part 3. One sequential Sonnet
implementer. Frontend, plus one additive Go wire field (`Note.Arg`, outside-subset notes only, D2). No note-text
change.

Owner feedback 2026-12-02 on the Part 2 cards ("almost perfect"):

1. Explanations take too much space. Put them behind a tooltip or to the right, so reading the command never means
   reading them.
2. Moving from the first line to the next breaks the reading flow. Make the eye path efficient.
3. Titles are hard to read and partly redundant; "I simply don't feel like reading them".

Added requirement (owner, after the first plan draft): a flag note sits next to its flag, inline beside the flag's
pill, value or raw token on the same line, never on a new line below it. Only where the note can be attached to that
flag; otherwise a fallback row stays (D2 says when). Owner answers: (1) destructive notes keep muted text with a
tone-coloured glyph; (3) "titles" are the row labels and headings.

## Today (18 crops in `scratchpad/p795b/` viewed; source via codegraph)

Card anatomy, top to bottom (`ApprovalItemCard.vue` 148-312, `ExecBody.vue`, `ExecFields.vue` 74-222):

- Header title (`approval-target`): target name (`text-kira-lg font-medium`), then `where` parts muted mono
  (`execWhere`, `kinds.ts` 401): binary and server, or the request host for curl.
- Verdict line: effect badge (Read/Write/Destructive), facts (Outside subset, Agent declared ...), countdown.
- Exec box: headline, then `ApprovalDetails` (`KeyValueList columns="approval"`: `grid-cols-[6rem_minmax(0,1fr)]`).
- `ExecRawCommand`: `SectionHeading` "RAW COMMAND" (uppercase small caps).

Left edges measured on the 2x crops (CSS px = crop px / 2):

```
x=30  headline: [action icon] verb  [subject icon] subject chip         text-kira-lg
x=29  row label (dt, muted text-kira-sm)
x=137 row icon (13px, tone colour)       x=137 pill badge (pill rows have no row icon)
x=156 row value text (ExecValue)
x=156 note under the value (glyph + tone-coloured text), own line
x=248 pill hint, beside the pill, tone-coloured
```

Four left edges for the content the owner reads (30, 137, 156, 248). Reading "run alpine" at x=30 (large), the eye
drops to the muted label "Command" at x=29, then jumps right 127px to "ls /data". Every following line repeats
that zig-zag: label, icon, value. Notes add a full line under each value (docker run: 3 of 9 lines are notes), in
warn/error colour, so they pull the eye harder than the values.

Title rows per card (visible text the owner calls titles):

| Card | Header title | Row labels (dt) | Other |
|---|---|---|---|
| docker run | `colima docker unix:///tmp/colima.sock` | Command, Ports, Environment, Mounts, Options | RAW COMMAND |
| docker rm force | `prod docker tcp://10.0.0.5:2376` | Effects | RAW COMMAND |
| gh merge | `acme/api gh github.com` | Merge method, Effects | RAW COMMAND |
| gh api | `acme/api gh github.com` | Method, Fields, Display | RAW COMMAND |
| kubectl get | `acme-staging kubectl https://...:6443` | Selector, Scope, Output, Display | RAW COMMAND |
| kubectl scale | `acme-staging kubectl https://...:6443` | Namespace, Replicas | RAW COMMAND |
| git worktree remove | `api git /home/test/work/api` | Effects | RAW COMMAND |
| curl read / write | `api.acme.example api.acme.example` | Headers (request view) | RAW COMMAND |
| select / keep | `api.acme.example api.acme.example` | Headers; Return / Keeps box | RAW COMMAND |
| outside subset | `Unclassified command https://...` | Command, Flag notes | |

Redundant:

- Pill band labels (Effects, Options, Display, Scope, Runtime, Storage): the pill names itself ("Force", "Remove on
  exit", "All namespaces"); tone and icon carry the danger. The band word adds nothing.
- Labels whose value shape says it: Ports (`8080 -> 80`), Mounts (`./data -> /data ro`), Environment (`LOG = debug`),
  Fields (`state = open`), Method (`GET` chip), Command (terminal icon, command text), outside "Command" (the raw
  lines). Each also has its own icon.
- curl header: host twice (`target.name` and the `host` where part are the same string).
- "RAW COMMAND": uppercase muted small caps, the hardest text on the card to read, and a different toggle style than
  the "Details" link three lines below.

Not redundant (value alone is ambiguous): Namespace (`default`), Replicas (`3`), Selector (`app=web`), Output
(`wide`), Merge method (`squash`), Last lines, Since, Limit, Author, Working directory, User, Time limit (s),
Writes output to, Container, and every other plain-shaped valued field.


## Design

### D1: one grid, one value edge (eye flow, item 2)

`ExecFields` stops using `ApprovalDetails`. It owns one 2-column CSS grid; headline and rows share its columns
through `grid-cols-subgrid`, so every value, the headline verb included, starts at one x.

```
col 1: key (max-content, right-aligned: caption + icon)   col 2: line (value or pill, then its note inline)
```

docker run, after (wide container):

```
   ▷  run  ⬚ alpine
   ⌨  ls /data
   ⏚  8080 → 80   ⚠ Opens a host port to the host's network.
   ⊡  LOG = debug   ⓘ Visible to anyone who can `docker inspect` it.
   ⤷  ./data → /data  [🔒 ro]
      cache → /cache  [🔓 rw]   ⚠ The container can change these host files.
      [🗑 Remove on exit]   Its filesystem is lost when it stops.
      › Raw command
```

kubectl scale and get, after:

```
             ↔  scale  [⧉ deployment] orders-api          kubectl get:      👁  get  [▢ pods]
 Namespace  {}  default                                         Selector  ⊽  app=web
  Replicas  ≋   3                                                          [{} All namespaces]   Every namespace ...
                                                                  Output  ▤  wide
                                                                           [✓ Show labels]
```

gh merge, after:

```
              ⑂  pr merge  ⇅ #12
 Merge method ⑂  squash   ⓘ All commits become one commit on the base branch.
                 [🗑 Delete branch]   Removes the head branch once merged.
                 [⑂ Auto-merge]   Merges later, once checks pass, without asking again.
```

Rules:

- Col 1 (key) holds, right-aligned (`justify-self-end`), an optional caption (D3) and the row's icon. Icons form one
  vertical line right beside the values. Pill lines have an empty key cell (the pill carries its icon).
- Col 2 is the single scan column: headline verb, subjects, every value, every pill, each followed on the same line
  by its note (D2).
- Headline loses its size jump: verb `font-data text-kira-md font-semibold text-fg` (was `text-kira-lg
  font-medium`); the action icon stays tone-coloured in col 1. Same size as the rows; weight and the tone icon mark it.
- One line per value. Multi-value fields (mounts, ports, env) stack their values in col 2, one per line, each with
  its own note inline, so a note sits on the line of the value it explains (rw mount note on the `cache` line). `kv`
  values also go one per line (they flowed with wrap before).
- Pill blocks: note-less pills of a block pack on one line (`flex flex-wrap gap-1`); each pill with a note gets its
  own line, pill then note. Order inside a block unchanged (wire order).
- Long field: more than 6 values shows the first 6 lines, then a `Button variant="link" size="inline"` toggle with
  `common.action.showMore.label` / `showLess.label`, testid `${prefix}-field-toggle`. `ClampedContent` goes from
  `ExecFields` (it clamps by height and would cut a note off its line).
- Gaps: `gap-x-2 gap-y-1`, `items-baseline` on each line, so caption, value and note share a baseline.
- `@container` on the root; narrow mode below `@xl` (36rem), see D2.

Markup (one DOM, semantics kept):

```html
<div class="@container" data-testid="${prefix}-fields">
  <div class="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-2 gap-y-1">
    <div class="col-span-full grid grid-cols-subgrid items-baseline" data-testid="${prefix}-headline">
      <span class="justify-self-end">[action icon, sr-only label]</span>
      <div class="flex flex-wrap ...">verb, subjects</div>
    </div>
    <dl class="col-span-full grid grid-cols-subgrid gap-y-1 m-0">
      <div class="contents" v-for="line">                 <!-- one group per line -->
        <dt>  caption + icon (first line of a field) | absent on continuation lines </dt>
        <dd class="col-start-2 flex min-w-0 items-baseline gap-x-2">
          <value or pill class="shrink-0 max-w-full" />  <ExecNote class="min-w-0 flex-1" />
        </dd>
      </div>
    </dl>
  </div>
</div>
```

- `dt` exists once per row field and once per pill block, never for the headline, as today: the `dt` text lists in
  `approvals-exec.spec.ts` 42, 99 and `approvals-exec-order.spec.ts` 120 stay valid. A `dt` whose caption is hidden
  (D3) keeps the label in `sr-only`.
- `data-field` stays once per field, in wire order (on the headline spans, the first value `dd` of a row, each pill
  wrapper), so `approvals-exec-order.spec.ts` CASES pass unchanged.
- testids kept: `${prefix}-fields`, `-headline`, `-field-<id>` (on the first value `dd` of a row field, on the pill
  `Badge`), `-options` / `-pills-<group>` (pill block's first value `dd`), `-field-note` (note span, `data-tone`),
  `-field-toggle`, `exec-mount-mode`.

### D2: each note inline beside its flag (item 1 and the added requirement)

Decision: the note sits on the flag's own line, right after the flag's pill, value or raw token, in muted small text.
No separate column, no line below. On narrow cards it collapses to a popover trigger at the same spot. Not
tooltip-only.

Reasons:

- Same line, after the value: reading the command means reading col 2 left to right up to the value; the note is the
  tail of the line, in a quieter style, skipped by choice. The owner asked for "next to the flag": a far right column
  (first draft) separates note and flag by a gap the eye has to cross.
- Danger notes ("Discards uncommitted changes in that worktree.") must stay visible on an approval card: a
  tooltip-only note would be a safety fact a person approves without seeing.
- Tooltips do not open on touch or on focus of a non-focusable element. Exec cards never reach the phone
  (`mobileApprovalKinds` answers only `details.edit` and `task.create`); narrow mode covers a narrow desktop pane.

`ExecNote.vue` (new), one note:

- Wide (`@xl` and up): `<span data-testid="${prefix}-field-note" :data-tone>` with `TONE_GLYPH[tone]` 12px and the
  text, `text-kira-sm text-muted-foreground`. Tone colours the glyph only (`TONE_TEXT[tone]` for warn/error,
  `text-ok` for ok, muted for info/neutral), never the text (owner answer 1). A long note wraps under itself
  (`min-w-0 flex-1`), never under the value: the line keeps a hanging indent at the note's start.
- Narrow (below `@xl`): the span is `@max-xl:hidden`; a shadcn-vue `Popover` trigger sits in its place: `Button
  variant="ghost" size="kira-icon"` with the tone glyph (tone-coloured), `aria-label` = new key
  `studio.dbMcp.approval.exec.note.label` ("Why it matters"), testid `${prefix}-note-trigger`, `@xl:hidden`.
  `PopoverContent` holds the note text (`text-kira-sm`, `max-w-xs`). Opens on click, tap, Enter and Space; Escape
  closes (reka-ui). The note text renders once in the span at every width (hidden by CSS when narrow), so tests read
  one `-field-note` per note at any width; the popover copy exists only while open.

Which notes attach, and where (every `FlagNote` in `notes.go`):

| Source | Wire today | Attaches to | Fallback |
|---|---|---|---|
| Classified card, flag with a value (`publish`, `volume`, `env`, `replicas` 0, gh `method` DELETE, `squash`/`rebase`/`merge` as merge method) | `FieldValue.Note` on the value the flag filled (`fieldBuilder.flag`, R1) | that value's line, after the value | none needed |
| Classified card, boolean flag (`rm`, `force`, `delete-branch`, `auto`, `yes`, `paginate`, `all-namespaces`, `dry-run`, `no-cache`, `volumes`, `all`, `location`, git `force`/`x`/`d`/`D`/`delete`/`no-ff`/`set-upstream`/`squash`) | `FieldValue.Note` on the pill's valueless value | the pill's line, after the pill | none needed |
| Outside card (`Plan.Notes`, `OutsideNotes`: kubectl `grace-period`/`force`/`all`, docker `privileged`/`network`/`pid`/`entrypoint`, gh `admin`, git `push -f`, and every classified note found lexically) | `Note{Flag: "--"+Long}`; the argv spelling is lost (`-f` matched by short letter shows as `--force`) | the raw line holding the flag token as written, after that line (after its ` \`) | fallback row, see below |

Classified cards need no wire change: the attachment is already in the wire (the note rides on the value of the field
the flag fills). One gap to guard: a note on a flag whose field is `FieldNone` would be dropped by
`fieldBuilder.add`; none exists today. New Go test `TestNotesHaveField` (`registry_test.go`): every renderer `Notes`
entry names a flag whose field id is not `FieldNone`.

Outside cards need one Go change, because the frontend cannot map `--force` to a `-f` token:

- `execcmd.Note` (`view.go` 58) gets `Arg string \`json:"arg,omitempty"\``: the flag as written in argv, without an
  attached `=value` (`-f`, `--force`, `--grace-period`). Set only by `OutsideNotes`; `noteHits` returns the spelling
  it matched (`(string, bool)`). Facts (`Result.Facts`) leave it empty; `omitempty` keeps their JSON unchanged.
- Wire: `packages/shared/domain/dbmcp.ts` note schema adds `arg: z.string().optional()`.
- Frontend (`ExecRawLines` gets an optional `notes` prop): a note attaches to the raw line that holds a `KindFlag`
  token whose text equals `note.arg`. `OutsideView` emits the flag name as its own token (split at `=` for `--long=v`),
  so the match is exact.

Fallback row ("Flag notes", `studio.dbMcp.approval.exec.notes.label`, kept) lists, as today, only notes that cannot
attach:

- the outside card has no view (`payload.view` null: raw shown as `ApprovalCode`);
- `note.arg` is empty (payload from a build before this change; items live in memory, so only during an upgrade);
- no raw line holds a token equal to `note.arg`;
- a second note would land on a line that already has one (two noted flags on the head line, before the verb):
  the first attaches, the rest fall back.

The row renders only when it has notes, so the key stays used and `check-catalog --unused` stays green.

Rules R1-R5 (Part 2 D3) stay: the frontend shows exactly the notes the wire carries, once. No frontend dedupe returns.
No note text moves.

### D3: titles (item 3)

Row captions:

- Pill blocks: no visible caption. Band label (`pillLabel`) stays `sr-only` in the `dt`. i18n keys
  `exec.runtime/storage/display/options.label`, `common.field.scope.label`, `studio.settings.exec.rule.effects.label`
  stay used (sr-only).
- Self-evident valued fields: no visible caption; label `sr-only` in `dt`, and the col-1 icon gets a `TextTooltip`
  with the label (hover reveals it). Self-evident when `shape` is `port`, `mount`, `kv`, `kind` or `body`, or the
  field id is in `SELF_EVIDENT = ['command', 'method', 'endpoint', 'args', 'image', 'url']`. The set lives in
  `execGlyphs.ts` next to `FIELD_ICON` (`captioned(id, shape): boolean`).
- Every other valued field: visible caption in col 1, left of its icon (testid `${prefix}-caption`), `text-kira-sm
  text-muted-foreground`, sentence case as Go sends it (`fieldLabels`), no colon. Right-aligned, so caption, icon and
  value read as one short phrase ("Replicas ≋ 3").
- Outside card: its "Command" caption goes (the raw lines say it).

Header title: `execWhere` and the `exec.response` `where` drop any part whose text equals `item.target.name` (curl
host shown once). Other headers unchanged.

Raw command toggle (`ExecRawCommand.vue`): `SectionHeading` uppercase goes. Use the Details toggle's look
(`ApprovalItemCard.vue` 288-299): `Collapsible` + `CollapsibleTrigger as-child` + `Button variant="link-meta"
size="inline" class="gap-1"`, chevron icon, sentence case `studio.dbMcp.approval.exec.raw.label` ("Raw command").
Rendered through an `ExecFields` default slot placed in col 2, so it starts at the value edge. `aria-expanded`,
testid `${prefix}-raw-toggle` kept.

Verdict line and countdown: unchanged.

### D4: curl box

`ApiRequestView` is shared with the review's Request section and keeps its own layout (request line, body, Headers
row). The curl fields under it (`maxTime`, `followRedirects`, `location` note) come through `ExecFields` and get
D1-D3. Open owner question 1.

## Scope and files (one implementer)

In scope: exec card layout (`ExecFields`), notes inline beside their flag for classified and outside cards, captions,
raw toggle, curl header dedupe, `Note.Arg` on outside notes. Out of scope: note texts (P798), `ApiRequestView`,
verdict line, `ApprovalItemCard`, `ApprovalDetails`, `KeyValueList`.

| File | Change |
|---|---|
| `apps/kira-space/internal/execcmd/view.go` | `Note.Arg` |
| `apps/kira-space/internal/execcmd/outside.go` | `noteHits` returns the matched spelling; `OutsideNotes` sets `Arg` |
| `apps/kira-space/internal/execcmd/view_test.go` | `TestOutsideNotes`: `Arg` for `--force`, `-f`, `--grace-period=0`, `--grace-period 0` |
| `apps/kira-space/internal/execcmd/registry_test.go` | `TestNotesHaveField` |
| `packages/shared/domain/dbmcp.ts` | note schema `arg` optional |
| `apps/kira-space/tests/contract/*.json` | regenerate: only outside-note entries gain `arg` (review the diff: nothing else may change) |
| `apps/kira-space/frontend/src/studio/approvals/ExecFields.vue` | D1 grid, lines model, captions, inline notes, long-field toggle, slot; drop `ApprovalDetails`, `ApprovalDetailItem`, `ClampedContent` |
| `apps/kira-space/frontend/src/studio/approvals/ExecNote.vue` (new) | one note: span + narrow popover trigger |
| `apps/kira-space/frontend/src/studio/approvals/execGlyphs.ts` | `SELF_EVIDENT`, `captioned(id, shape)` |
| `apps/kira-space/frontend/src/studio/approvals/ExecRawLines.vue` | optional `notes` prop; each line a flex row, `ExecNote` after the line; returns the unattached notes (`emit('unattached')` or a shared helper `attachNotes(lines, notes)` in `execTokens.ts`; prefer the pure helper, called by `ExecBody`) |
| `apps/kira-space/frontend/src/studio/approvals/execTokens.ts` | `attachNotes(lines, notes): { byLine: Map<number, Note>, rest: Note[] }` |
| `apps/kira-space/frontend/src/studio/approvals/ExecRawCommand.vue` | link-meta toggle |
| `apps/kira-space/frontend/src/studio/approvals/ExecBody.vue` | outside box: no "Command" caption, `notes` to `ExecRawLines`, fallback row only for `rest`; `ExecRawCommand` into the `ExecFields` slot |
| `apps/kira-space/frontend/src/studio/approvals/ExecResponseBody.vue` | `ExecRawCommand` into the `ExecFields` slot |
| `apps/kira-space/frontend/src/studio/approvals/kinds.ts` | `where`: drop part equal to target name |
| `packages/theme/src/i18n/en.json` | add `studio.dbMcp.approval.exec.note.label` "Why it matters" |
| `apps/kira-space/tests/ui/studio/approvals-exec-layout.spec.ts` (new) | UI half |
| `apps/kira-space/tests/ui/studio/approvals-exec.spec.ts` | outside case (~185-195): notes on their raw lines |
| `apps/kira-space/tests/screenshots/studio/execReview.shot.ts` | check `contains` (sr-only text still matches); add narrow crop and an outside `-f` crop |
| `docs/ARCHITECTURE.md` 1478 | rewrite the `ExecFields` bullet: grid, value edge, inline notes, captions rule, narrow popover, outside notes by `Note.Arg` with fallback row, raw toggle |

Frontend rules: `<script setup lang="ts">` only; Tailwind utilities, no scoped `<style>`; Popover, Button,
Collapsible from `@theme/components/ui/*` (shadcn-vue); `TextTooltip` for icon labels. Container queries are CSS; no
resize observer. No store, no query.

## Tests (split at IPC boundary)

Backend half:

- `TestOutsideNotes` (`view_test.go` 352) extended: `Arg` is the spelling as written (`-f` for `git push -f`,
  `--grace-period` for `--grace-period=0` and `--grace-period 0`).
- `TestNotesHaveField`: every renderer note can attach to a field.
- Flow: the outside-subset contract scenario in `dbmcp-exec` (the one behind `exec-review-kubectl-outside-notes`)
  asserts each `notes[i].arg` and that the view holds a flag token with that text. Add a `git push -f` outside
  scenario in the same flow file (contract key `outsideShortFlag`) asserting `arg: "-f"`. The implementer locates the
  flow file by the contract key with `codegraph_explore`.
- Classified cards: no new backend assertion; the existing `cardOrder*` flow checks already pin the same contract keys
  and the notes ride on their values.
- Budget: `Note.Arg` is card data, not tool text. `TestGrammarBudget` and `toollist_budget_test.go` must stay green;
  run them once (they are in the touched packages' test runs anyway). No `budget.tsv` change expected.

UI half, `approvals-exec-layout.spec.ts` (contracts `dbmcp-exec-cli`, `dbmcp-exec`, `ade-git-exec`), by geometry and
testid, never by note text (P798 may change it):

1. `dockerRunMount`: one value edge. Left x of the headline verb, `command`, `ports`, `env`, first mount value and
   the `autoRemove` pill equal (within 1px).
2. `dockerRunMount`: each `-field-note` is on its flag's line: vertical centre within the value's box, left x after
   the value's right x, gap under 16px. The rw mount note is on the `cache` line. No note's top is below its line.
3. `ghMerge`, `dockerRmForce`, `ApprovalsService.List#worktreeRemove` (`ade-git-exec`): each pill note on its pill's
   line, right after it.
4. Captions: `dockerRunMount` 0 visible `exec-approval-caption`; `scale` `['Namespace', 'Replicas']`;
   `cardOrderKubectlGet` `['Selector', 'Output']`; `dt` text lists unchanged.
5. Tooltip: hover the `ports` icon, tooltip text `Ports`.
6. Narrow: `page.setViewportSize({ width: 560, height: 900 })` (implementer confirms the container is then under
   36rem): `-field-note` hidden, one `exec-approval-note-trigger` per note at the end of its line; click opens a
   popover with the same text as the hidden span; Escape closes; focus + Enter opens.
7. Outside, kubectl contract: each note sits on the raw line holding its `arg` token; no "Flag notes" row.
   `outsideShortFlag`: the `--force` note sits on the `-f` line. Fallback: the same contract with `arg` removed from
   the notes (test-side edit) shows the "Flag notes" row with every note and none inline.
8. Header: `curlWrite` has no `approval-target-part` equal to the target name; `dockerRunMount` keeps `tool`,
   `server`.
9. Raw toggle: `exec-approval-raw-toggle` text `Raw command`, `text-transform: none`, left x at the value edge,
   toggles `aria-expanded`.

Existing specs that must pass unchanged: `approvals-exec-order.spec.ts` (its same-line pill-hint check still holds),
`approvals-exec-cli.spec.ts`, `approvals-exec-input.spec.ts`, `approvals-exec-kept.spec.ts`,
`approvals-exec-review.spec.ts`, `ade-v2-git-exec.spec.ts`, `console-explain.spec.ts`. Run these and the new spec
once near phase end. Visual baselines: PR CI.

## Crops (before/after)

- Before: `/tmp/claude-0/-home-user-kira-space/ea76eb03-3162-5100-9920-24a358a68259/scratchpad/p795b/*.png` (18,
  base `cf7d688f9`).
- After: `bash scripts/setup.sh` if bindings are missing, then `bun run screenshots -- execReview --workers=1`; convert
  each `screenshots/crop/exec-review-*.webp` to png into `.../scratchpad/p795c/`; open every one with Read.
- Add `exec-review-docker-run-narrow` (viewport 560 wide) and `exec-review-git-outside-short` (`git push -f`) to
  `CARDS`.
- Acceptance by looking, every card: one value edge from headline to last pill; every note on its flag's line right
  after the pill, value or raw token, muted with a tone glyph; no note on a line of its own except in the fallback
  row; no visible pill band label; captions only on ambiguous values; curl host once; raw toggle sentence case at the
  value edge; nothing clipped or overflowing at 1024 wide. Fix and reshoot until all pass. Commit body names the crops
  viewed. The orchestrator shows the owner before/after pairs (SPEC line 6).

## Commits

1. `feat(execcmd): outside notes carry the flag as written` (`Note.Arg`, `noteHits`, tests, schema, contracts).
2. `feat(approvals): exec card value edge and inline notes` (ExecFields, ExecNote, execGlyphs, i18n add).
3. `feat(approvals): exec card captions only where the value needs one`.
4. `feat(approvals): outside-subset notes beside their flag line` (ExecRawLines, attachNotes, ExecBody).
5. `fix(approvals): exec header shows the host once; raw toggle in sentence case`.
6. `test: exec card layout, both halves` (UI spec, outside case, flow assertions, `outsideShortFlag`).
7. `test(screenshots): exec review reading-flow crops`.
8. `docs: architecture exec card layout (P795 Part 3)`.

Checks per commit: `bun run typecheck`, `bun run lint` (includes `check-catalog --unused`, check-ui-primitives,
check-class-conflicts), `go test ./internal/execcmd/... ./internal/dbmcp/...` for commit 1. Hook green on every
commit; no `--no-verify`.

## P798 overlap (running now, separate worktree)

P798 edits Go text (`internal/llmprompts/registry.go`, `execcmd` grammar, `notes.go` texts, refusals,
`dbmcp/exec_tools.go`) and regenerates `tests/contract/dbmcp-exec*.json`, `e2e-settings-exec.json`.

Risks:

- Contracts: both phases regenerate `dbmcp-exec*.json`. Never hand-merge generated JSON: after rebase, regenerate on
  the rebased tree and review the diff (note texts from P798, `arg` from Part 3, nothing else).
- `execcmd` package: Part 3 touches `view.go` (`Note`), `outside.go`, `view_test.go`, `registry_test.go`. P798 may
  touch `outside.go` refusals and `registry_test.go` (`TestNotesNameFlags` text checks). Hunks are different; small
  conflict possible in test files: keep both.
- Budget tests: P798 shrinks text; `Note.Arg` adds no tool text. Rerun `TestGrammarBudget` and
  `toollist_budget_test.go` after rebase.
- UI specs asserting note text (`approvals-exec-order.spec.ts` 86, `approvals-exec-cli.spec.ts` 41, 54, 91, 119):
  Part 3 does not edit those lines; its new assertions use geometry and testids. `approvals-exec.spec.ts` outside case
  is edited by Part 3; P798 may edit its note-text lines: small hunk conflict possible.
- Longer or shorter notes only change the line tail; the value edge does not move.

Rebase: whichever lands second rebases onto the chapter branch. Spec files: keep Part 3's structure and locators,
take P798's note text. Regenerate contracts. Rerun `go test ./internal/execcmd/... ./internal/dbmcp/...`, the budget
tests, the touched flow tests and UI specs, and reshoot the exec crops once on the rebased tree.

## Open owner questions

1. curl request box (`ApiRequestView`: request line, body, Headers label column) keeps its own layout. Bring it onto
   the same grid in a follow-up?
2. A long note on a wide line wraps under itself (hanging indent at the note's start). Acceptable, or clamp to one
   line with the full text in the popover?
