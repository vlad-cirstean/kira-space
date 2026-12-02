# P795 Part 3: exec card reading flow

Base: `cf7d688f9` (chapter/v0.3.28, P795 Part 2 closed). Spec row: `SPEC.md` P795 Part 3. One sequential Sonnet
implementer. Frontend only: no Go, wire, contract or note-text change.

Owner feedback 2026-12-02 on the Part 2 cards ("almost perfect"):

1. Explanations take too much space. Put them behind a tooltip or to the right, so reading the command never means
   reading them.
2. Moving from the first line to the next breaks the reading flow. Make the eye path efficient.
3. Titles are hard to read and partly redundant; "I simply don't feel like reading them".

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

`ExecFields` stops using `ApprovalDetails`. It owns one CSS grid; headline and rows share its columns through
`grid-cols-subgrid`, so every value, the headline verb included, starts at one x.

```
col 1: key (max-content, right-aligned)   col 2: value (minmax(0,max-content))   col 3: aside (minmax(14rem,1fr))
```

docker run, after (wide container):

```
        ▷  run  ⬚ alpine
        ⌨  ls /data
        ⏚  8080 → 80                                   ⚠ Opens a host port to the host's network.
        ⊡  LOG = debug                                 ⓘ Visible to anyone who can `docker inspect` it.
        ⤷  ./data → /data  [🔒 ro]
           cache → /cache  [🔓 rw]                      ⚠ The container can change these host files.
           [🗑 Remove on exit]                          Its filesystem is lost when it stops.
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
 Merge method ⑂  squash                                  ⓘ All commits become one commit on the base branch.
                 [🗑 Delete branch]                        Removes the head branch once merged.
                 [⑂ Auto-merge]                            Merges later, once checks pass, without asking again.
```

Rules:

- Col 1 (key) holds, right-aligned (`justify-self-end`), an optional caption (D3) and the row's icon. Icons form one
  vertical line right beside the values. Pill lines have an empty key cell (the pill carries its icon).
- Col 2 (value) is the single scan column: headline verb, subjects, every value, every pill. Headline sits in col 2
  and spans col 2-3 (`col-span-2`), so a long subject does not widen col 2.
- Headline loses its size jump: verb `font-data text-kira-md font-semibold text-fg` (was `text-kira-lg
  font-medium`); the action icon stays tone-coloured in col 1. Same size as the rows; weight and the tone icon mark it.
- One line per value. Multi-value fields (mounts, ports, env) stack their values in col 2, one per line, each with
  its own aside cell (D2), so a note sits on the line of the value it explains. `kv` values also go one per line
  (they flowed with wrap before) so each env note has its line.
- Pill blocks: note-less pills of a block pack on one line (`flex flex-wrap gap-1`); each pill with a note gets its
  own line with the note in the aside. Order inside a block unchanged (wire order).
- Long field: more than 6 values shows the first 6 lines, then a `Button variant="link" size="inline"` toggle with
  `common.action.showMore.label` / `showLess.label`, testid `${prefix}-field-toggle`. `ClampedContent` goes from
  `ExecFields` (it clamps by height and cannot keep per-value aside cells aligned).
- Gaps: `gap-x-2 gap-y-1`, `items-baseline` on each line, so caption, value and aside share a baseline.
- `@container` on the root; narrow mode below `@xl` (36rem): grid drops col 3
  (`@max-xl:grid-cols-[max-content_minmax(0,1fr)]`), see D2.

Markup (one DOM, semantics kept):

```html
<div class="@container" data-testid="${prefix}-fields">
  <div class="grid grid-cols-[max-content_minmax(0,max-content)_minmax(14rem,1fr)] gap-x-2 gap-y-1
              @max-xl:grid-cols-[max-content_minmax(0,1fr)]">
    <div class="col-span-full grid grid-cols-subgrid items-baseline" data-testid="${prefix}-headline">
      <span class="justify-self-end">[action icon, sr-only label]</span>
      <div class="col-span-2 @max-xl:col-span-1 flex flex-wrap ...">verb, subjects</div>
    </div>
    <dl class="col-span-full grid grid-cols-subgrid gap-y-1 m-0">
      <div class="contents" v-for="line">            <!-- one group per line -->
        <dt>  caption + icon (first line of a field) | absent on continuation lines </dt>
        <dd class="col-start-2">  value / pill(s) + narrow-mode note trigger </dd>
        <dd class="@max-xl:hidden">  aside note, or empty (aria-hidden) </dd>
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
  `Badge`), `-options` / `-pills-<group>` (pill block's first value `dd`), `-field-note` (aside span, `data-tone`),
  `-field-toggle`, `exec-mount-mode`.

### D2: explanations in the aside column (item 1)

Decision: right-hand column on wide cards, a popover trigger on narrow ones. Not tooltip-only.

Reasons:

- Danger notes ("Discards uncommitted changes in that worktree.", "Removes running containers without stopping them
  first.") must stay visible on an approval card: a tooltip-only note would be a safety fact a person approves without
  ever seeing. The aside keeps every note on screen but out of the scan column: the eye runs down col 2 and stops; the
  notes are to the right, read on demand.
- Tooltips do not open on touch and do not open on keyboard focus of a non-focusable element. A tooltip-only note
  would need a focusable trigger per note anyway.
- Phone: `mobileApprovalKinds` (`mobile/approvals/kinds.ts`) answers only `details.edit` and `task.create`; exec cards
  never reach the phone. Narrow mode covers a narrow desktop window or split pane.

Aside cell (wide): `text-kira-sm text-muted-foreground`, `TONE_GLYPH[tone]` 12px before the text. Tone colours the
glyph only (`TONE_TEXT[tone]` for warn/error, `text-ok` for ok, muted for info/neutral), never the text: the value's
icon and the pill already carry tone at full strength, the aside stays quiet. Text wraps inside col 3; no clamp. The
pill hint today has no glyph: it gets one too (one note style on the card).

Narrow (below `@xl`): the aside `dd` is `@max-xl:hidden`; the value `dd` shows, after the value or pill, a shadcn-vue
`Popover` whose trigger is `Button variant="ghost" size="kira-icon"` with the tone glyph (tone-coloured) and
`aria-label` = new key `studio.dbMcp.approval.exec.note.label` ("Why it matters"), testid
`${prefix}-note-trigger`; `@xl:hidden`. `PopoverContent`
holds the note text (`text-kira-sm`, max-w-xs). Popover, not Tooltip: opens on click, tap, Enter and Space, closes on
Escape (reka-ui). The note text renders once in the aside span at every width (hidden by CSS in narrow mode), so tests
read one `-field-note` per note at any width; the popover copy exists only while open.

Rules R1-R5 (Part 2 D3) stay: the frontend shows exactly the notes the wire carries, once, beside the value or pill
that carries them. No frontend dedupe returns. No note text moves to or from Go.

Outside-subset card (`ExecBody.vue` 39-80): the "Flag notes" row goes. Each note sits in the aside of the raw line
whose first token equals `note.flag` (match on the flag text before `=`); a note with no matching line goes to an aside
on the last line. `ExecRawLines` gets an optional `notes` prop (`{ flag, text, tone }[]`) and the same 2/3-column
`@container` grid (lines in col 1-2, notes in col 3, narrow popover trigger). Without `notes` (inside
`ExecRawCommand`) its layout is unchanged. The copy button stays top-right.

### D3: titles (item 3)

Row captions:

- Pill blocks: no visible caption. Band label (`pillLabel`) stays `sr-only` in the `dt` and is the gutter-less row's
  accessible name. i18n keys `exec.runtime/storage/display/options.label`, `common.field.scope.label`,
  `studio.settings.exec.rule.effects.label` stay used (sr-only): `check-catalog --unused` stays green.
- Self-evident valued fields: no visible caption; label `sr-only` in `dt`, and the col-1 icon gets a `TextTooltip`
  with the label (hover reveals it). Self-evident when `shape` is `port`, `mount`, `kv`, `kind` or `body`, or the
  field id is in `SELF_EVIDENT = ['command', 'method', 'endpoint', 'args', 'image', 'url']`. The set lives in
  `execGlyphs.ts` next to `FIELD_ICON` (`captioned(id, shape): boolean`).
- Every other valued field: visible caption in col 1, left of its icon (testid `${prefix}-caption`): `text-kira-sm
  text-muted-foreground`, sentence case as Go sends it (`fieldLabels`), no colon. Right-aligned, so caption, icon and
  value read as one short phrase ("Replicas ≋ 3") with no jump.

Header title:

- `execWhere` and the `exec.response` `where`: drop any part whose text equals `item.target.name` (curl: host shown
  once). Other headers unchanged: name (context, repo, host) then binary and server, all useful.

Raw command toggle (`ExecRawCommand.vue`): `SectionHeading` uppercase goes. Use the Details toggle's look
(`ApprovalItemCard.vue` 288-299): `Collapsible` + `CollapsibleTrigger as-child` + `Button variant="link-meta"
size="inline" class="gap-1"`, chevron icon, sentence case `studio.dbMcp.approval.exec.raw.label` ("Raw command").
Placed in col 2 (`col-start-2` inside the grid, or `pl-[var(--exec-key-w)]`: implementer puts it inside the
`ExecFields` grid via a slot, see Files), so it starts at the value edge too. `aria-expanded`, testid
`${prefix}-raw-toggle` kept. `SectionHeading` import removed if unused here.

Verdict line and countdown: unchanged (owner did not name them; out of scope).

### D4: curl box

`ApiRequestView` is shared with the review's Request section (`ExecResponseBody.vue`) and has its own request line,
body editor and a Headers `ApprovalDetails`: unchanged in this phase. The curl fields under it (`maxTime`,
`followRedirects`) come through `ExecFields` and get D1-D3. Open owner question 2.

## Files (one implementer, ownership)

| File | Change |
|---|---|
| `apps/kira-space/frontend/src/studio/approvals/ExecFields.vue` | D1 grid, lines model, captions, aside, narrow popover, long-field toggle; drop `ApprovalDetails`, `ApprovalDetailItem`, `ClampedContent`; default slot after the last line (`col-start-2`) for the raw toggle |
| `apps/kira-space/frontend/src/studio/approvals/ExecNote.vue` (new) | one note: aside span (`-field-note`, glyph, text) or narrow trigger + `Popover`; prop `mode: 'aside' \| 'trigger'`, `tone`, `text`, `prefix` |
| `apps/kira-space/frontend/src/studio/approvals/execGlyphs.ts` | `SELF_EVIDENT`, `captioned(id, shape)` |
| `apps/kira-space/frontend/src/studio/approvals/ExecRawCommand.vue` | link-meta toggle (D3) |
| `apps/kira-space/frontend/src/studio/approvals/ExecRawLines.vue` | optional `notes` prop, aside per line (D2 outside) |
| `apps/kira-space/frontend/src/studio/approvals/ExecBody.vue` | outside box: drop Flag notes row and its `ApprovalDetails` wrapper, pass `notes` to `ExecRawLines`; `ExecRawCommand` into `ExecFields` slot |
| `apps/kira-space/frontend/src/studio/approvals/ExecResponseBody.vue` | `ExecRawCommand` into `ExecFields` slot |
| `apps/kira-space/frontend/src/studio/approvals/kinds.ts` | `execWhere`, `exec.response` `where`: drop part equal to target name |
| `apps/kira-space/frontend/src/studio/approvals/ExecValue.vue` | `kv`: unchanged markup; parent stacks values. Only touch if a value needs `items-baseline` alignment fixes |
| `packages/theme/src/i18n/en.json` | add `studio.dbMcp.approval.exec.note.label` "Why it matters"; remove `studio.dbMcp.approval.exec.notes.label` ("Flag notes") once unused |
| `apps/kira-space/tests/ui/studio/approvals-exec-layout.spec.ts` (new) | UI half, below |
| `apps/kira-space/tests/ui/studio/approvals-exec.spec.ts` | outside test (lines ~185-195): notes now in raw-line asides; locator `exec-approval-notes` replaced |
| `apps/kira-space/tests/screenshots/studio/execReview.shot.ts` | `contains` strings that are now sr-only still match (check); add a narrow crop |
| `docs/ARCHITECTURE.md` 1478 | rewrite the `ExecFields` bullet: grid, value edge, aside, captions rule, popover narrow mode, outside notes per line, raw toggle |

Untouched: all Go (`internal/execcmd`, `internal/dbmcp`), `tests/contract/*.json`, `packages/shared/domain/dbmcp.ts`,
`ApprovalItemCard.vue`, `ApprovalDetails.vue`, `KeyValueList.vue`, `ApiRequestView.vue`.

Frontend rules: `<script setup lang="ts">` only; Tailwind utilities, no scoped `<style>`; Popover, Button,
Collapsible from `@theme/components/ui/*` (shadcn-vue); `TextTooltip` from `@theme/components/TextTooltip.vue` for
the icon labels. No new composable (container queries are CSS; no resize observer needed). No store, no query.

## Tests (split at IPC boundary)

Backend half: none new. The wire is unchanged (no Go edit, no contract regenerated); the flow tests' `cardOrder*`
checks already assert the field order of the same contract keys the UI half renders. State this in the Result.
Budget tests (`TestGrammarBudget`, `toollist_budget_test.go`) are unaffected: no Go text changes. If the implementer
finds a Go change unavoidable, stop and report: it collides with P798.

UI half, `approvals-exec-layout.spec.ts` (contracts `dbmcp-exec-cli`, `dbmcp-exec`, `ade-git-exec`), assertions by
geometry and testid, never by note text (P798 may change note text):

1. `dockerRunMount`: one value edge. Left x of the headline verb, the `command`, `ports`, `env`, first mount value
   and the `autoRemove` pill are equal (within 1px).
2. `dockerRunMount`: every `-field-note` lies right of col 2 (its left x > the right x of every value `dd`), all
   notes share one left x, and each note's vertical centre is within its own line's value box (rw mount note on the
   `cache` line, not the `./data` line).
3. `ghMerge`: each pill note on its pill's line (centre within pill height); pills share the value edge with
   `squash`.
4. Captions: `dockerRunMount` shows no visible caption (`toBeHidden` on each `dt` text node not `sr-only`; assert via
   `exec-approval-caption` testid count 0); `scale` shows visible captions `['Namespace', 'Replicas']`;
   `cardOrderKubectlGet` shows `['Selector', 'Output']` (pill bands hidden), while `dt` text lists stay as today.
5. Tooltip: hover the `ports` icon, tooltip text is `Ports`.
6. Narrow: `page.setViewportSize({ width: 560, height: 900 })` with the approvals dialog open (container below
   36rem; implementer confirms the dialog width there): `-field-note` hidden, `exec-approval-note-trigger` visible
   per note; click one, `PopoverContent` shows the same text as the hidden aside span; Escape closes; focus trigger
   and press Enter opens.
7. Header: `curlWrite` card has no `approval-target-part` with the target name text; `dockerRunMount` keeps `tool`
   and `server` parts.
8. Outside (`approvals-exec.spec.ts` outside case, updated): each note sits on the raw line of its flag (same line
   centre); no "Flag notes" text.
9. Raw toggle: `exec-approval-raw-toggle` text is `Raw command` (not uppercase via CSS: `text-transform` is `none`),
   starts at the value edge, toggles `aria-expanded`.

Existing specs that must pass unchanged: `approvals-exec-order.spec.ts` (all), `approvals-exec-cli.spec.ts`,
`approvals-exec-input.spec.ts`, `approvals-exec-kept.spec.ts`, `approvals-exec-review.spec.ts`,
`ade-v2-git-exec.spec.ts`, `console-explain.spec.ts` (shares testids). Run only these and the new spec, once, near
phase end. Visual baselines: PR CI.

## Crops (before/after)

- Before: `/tmp/claude-0/-home-user-kira-space/ea76eb03-3162-5100-9920-24a358a68259/scratchpad/p795b/*.png` (18,
  base `cf7d688f9`).
- After: `bash scripts/setup.sh` if bindings are missing, then `bun run screenshots -- execReview --workers=1`; convert
  each `screenshots/crop/exec-review-*.webp` to png into `.../scratchpad/p795c/`; open every one with Read.
- Add one narrow crop `exec-review-docker-run-narrow` (viewport 560 wide; popover triggers instead of asides) to the
  `CARDS` list.
- Acceptance by looking, every card: one value edge from headline to last pill; no note line under a value; notes in
  one right column, muted, glyph tone-coloured; no visible pill band label; captions only on ambiguous values,
  right-aligned beside their icon; curl host once; raw toggle sentence case at the value edge; nothing clipped or
  overflowing at 1024 wide. Fix and reshoot until all pass. Commit body names the crops viewed. The orchestrator shows
  the owner before/after pairs (SPEC line 6: owner approval before review).

## Commits

1. `feat(approvals): exec card value edge and note column` (ExecFields, ExecNote, execGlyphs, i18n add).
2. `feat(approvals): exec card captions only where the value needs one` (captions, tooltips).
3. `feat(approvals): outside-subset notes beside their raw line` (ExecRawLines, ExecBody, i18n remove).
4. `fix(approvals): exec header shows the host once; raw toggle in sentence case` (kinds.ts, ExecRawCommand).
5. `test(ui): exec card layout` (new spec, updated outside case).
6. `test(screenshots): exec review reading-flow crops` (shot file, crops viewed).
7. `docs: architecture exec card layout (P795 Part 3)`.

Checks per commit: `bun run typecheck`, `bun run lint` (includes `check-catalog --unused`, check-ui-primitives,
check-class-conflicts). Hook green on every commit; no `--no-verify`.

## P798 overlap (running now, separate worktree)

P798 edits Go text only (`internal/llmprompts/registry.go`, `execcmd` grammar, notes and refusal strings,
`dbmcp/exec_tools.go`) and regenerates `tests/contract/dbmcp-exec*.json`, `e2e-settings-exec.json`. It plans no
frontend change.

Risks:

- Contracts: Part 3 reads them, never writes them. No conflict.
- UI specs asserting note text (`approvals-exec-order.spec.ts` 86, `approvals-exec-cli.spec.ts` 41, 54, 91, 119): if
  P798 shortens a note, those lines change in P798. Part 3 does not edit those lines; new assertions use geometry and
  testids only. Conflict only if both edit the same hunk.
- `approvals-exec.spec.ts` outside case: Part 3 edits it (notes per line); P798 may edit its note-text lines.
  Possible small hunk conflict.
- `execReview.shot.ts` 223-245 hand-written refusal strings: P798 left them as out of scope; Part 3 does not touch
  them either (adds one CARDS entry elsewhere in the file).
- Longer or shorter notes reflow col 3 only; the value edge does not move. Part 3's layout absorbs P798 text changes.

Rebase: whichever lands second rebases onto the chapter branch. Conflicts in the spec files above: keep Part 3's
structure and locators, take P798's note text. Then rerun the touched UI specs and reshoot the exec crops once on the
rebased tree (notes in the aside may wrap differently).

## Open owner questions

1. Danger notes in the aside use muted text with a tone-coloured glyph. Keep the error tone on the text of
   destructive notes (git `--force`, docker `rm -f`) instead? Plan default: muted, since the pill and verdict are red.
2. curl request box (`ApiRequestView`: request line, body, Headers label column) keeps its own layout. Bring it onto
   the same grid in a follow-up?
3. "Titles": plan reads it as the row labels, the pill band labels, "RAW COMMAND" and the duplicated curl host. If
   the owner meant the header line (`colima docker unix:///...`) or the verdict badges, say so.
