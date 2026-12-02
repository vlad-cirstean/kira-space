# P795 Part 4: exec card notes column and labels back

Base: `662a67eec` (chapter/v0.3.28, P795 Part 3 done, P798 done). Spec row: `SPEC.md` P795 Part 4. One sequential
Sonnet implementer. Frontend only: no Go, no wire, no contract change. Last implementation phase of the chapter: the
non-UI full run started on the Part 3 head is void and reruns on the Part 4 head.

Owner feedback 2026-12-02 on the Part 3 crops (`scratchpad/p795c/`), verbatim: "Space and align the explanations in
the same column. As now my eye goes over them while reading what the command does. Also the icons are not enough.
Bring the labels back."

1. Notes sit right after their value at ragged x (`8080 → 80 ⚠ Opens…`, `LOG = debug ⓘ Visible…`, `cache → /cache rw
   ⚠ The container…`): the eye runs into a note while still reading the command. All notes of a card go in one
   aligned column right of the command, with a clear gutter.
2. Icon-only keys (Part 3 `captioned()` hides self-evident captions, pill band labels are `sr-only`) do not say
   enough. Every row and every pill block shows its label as visible text next to its icon again.

## Today (crops viewed: docker-run, docker-run-narrow, docker-rm-force, kubectl-outside-notes, outside-short-flag, gh-merge, curl-write-exec, kubectl-get; source via codegraph)

- `ExecFields.vue`: `KeyValueList` (2 columns, `grid-cols-[max-content_minmax(0,1fr)]`, `gap-x-3`). `dt` col 1:
  caption (only when `captioned(id, shape)`) plus icon, else `TextTooltip` around the icon with an `sr-only` label.
  Pill block `dt` is `sr-only` (`pillLabel`). `dd` col 2 is a flex column of lines; each line is `flex
  items-baseline gap-x-2`: value (or pills) then `ExecNote`. Headline (action icon absolute in col 1, verb, subject
  chips) and the raw toggle slot sit in col 2.
- `ExecNote.vue`: two root nodes: the note span (`-field-note`, `@max-xl:hidden`) and a `Popover` trigger
  (`-note-trigger`, `@xl:hidden`).
- `ExecRawLines.vue`: per raw line `flex items-baseline gap-x-2`: line text then `ExecNote`.
- Note glyph left x read off the 2x crops (CSS px, about): docker run 133, 141, 212, 169 (4 notes); gh merge 192, 241,
  231; kubectl outside 183, 118; outside short flag 82, 169. No two notes of a card share an x.

Labels Go sends (`fieldLabels`, `execcmd/fields.go` 78): every field has one (`Command`, `Ports`, `Environment`,
`Mounts`, `Merge method`, `Selector`, `Namespace`, `Image`, `Pull request`, …). Band labels are frontend keys:
`common.field.scope.label` Scope, `studio.settings.exec.rule.effects.label` Effects, `exec.runtime.label` Runtime,
`exec.storage.label` Storage, `exec.display.label` Display, `exec.options.label` Options. There is no "Binary" or
"Target" label: the binary and server are the header `where` chips, unchanged.

## Design

### D1: three-column grid (label, command, notes)

```
col 1 key: caption + icon slot, right-aligned   col 2 command: value / pills   col 3 notes: one shared left edge
```

docker run, after (wide container):

```
                ▷  run  ⬚ alpine
       Command  ⌨  ls /data
         Ports  ⏚  8080 → 80                       ⚠ Opens a host port to the host's network.
   Environment  ⊡  LOG = debug                     ⓘ Visible to anyone who can `docker inspect` it.
        Mounts  ⤷  ./data → /data  [🔒 ro]
                   cache → /cache  [🔓 rw]         ⚠ The container can change these host files.
       Options     [🗑 Remove on exit]             ⚠ Its filesystem is lost when it stops.
                   › Raw command
```

gh merge, after:

```
                ⑂  pr merge  ⇅ #12
  Merge method  ⑂  squash                ⓘ All commits become one commit on the base branch.
       Effects     [🗑 Delete branch]    ⚠ Removes the head branch once merged.
                   [⑂ Auto-merge]        ⚠ Merges later, once checks pass, without asking again.
                   › Raw command
```

Grid, a new `KeyValueList` variant `columns: 'annotated'` (U113 forbids grid classes on `KeyValueList` and a raw
`<dl>`, so the columns live in `KeyValueList.vue`, additive):

```
wide:   grid-cols-[max-content_minmax(0,max-content)_minmax(14rem,1fr)]
narrow: @max-xl:grid-cols-[max-content_minmax(0,max-content)_auto]
```

- Col 2 is as wide as the widest value line of the card, never more than the space left after col 1 and a 14rem
  notes column. Col 3 takes the rest. So every note starts at one x, right of every value.
- The `@max-xl` variant needs an ancestor `@container`: `ExecFields` root already has it. Comment in
  `KeyValueList.vue` says so.
- Gutter: `gap-x-3` (12px) plus `pl-4` on the note (16px) = 28px between the widest value and the notes column.
- Rows: `dt` col 1. `dd` `col-start-2 col-span-2 grid grid-cols-subgrid gap-y-1`. Each line inside the `dd` is a
  `div` `col-span-2 grid grid-cols-subgrid items-baseline`, testid `${prefix}-line`: first child is the value cell
  (one `ExecValue`, or for a pill line one `div class="flex flex-wrap gap-1"` holding the pills), then `ExecNote`.
  Subgrid lines size the parent columns, so alignment holds across fields.
- Headline: `col-start-2 col-span-2` (no note). Raw command slot: `col-start-2 col-span-2`. Long-field toggle: first
  column of the `dd` subgrid.
- Wrapping: a value wider than col 2 wraps inside col 2 (ExecValue keeps `break-all` on lines and chips), never into
  col 3. A note wraps inside col 3 under its own first word. A note-less line still keeps its value in col 2 (strict
  columns; open question 2).
- Pill lines unchanged in grouping (`pillLines`): note-less pills pack in one value cell, a pill with a note has its
  own line.

### D2: `ExecNote` placement

- Both root nodes get `col-start-2` (they sit in a two-column line subgrid in `ExecFields` and in `ExecRawLines`); at
  any width one of them is `display: none`, so only one takes the cell. Keeping two roots keeps the sibling
  structure `approvals-exec.spec.ts` 196 relies on (`raw-line + field-note`).
- Note span: add `pl-4`; keeps `flex min-w-0 items-start gap-1 font-ui text-kira-sm text-muted-foreground`, glyph
  tone only.
- Trigger: add `justify-self-start`; no padding (narrow is tight). At narrow width all triggers share one x right
  after the widest value (col 3 is `auto`), instead of trailing each value.

### D3: labels back

- Every valued row: visible caption (`b.field.label`, testid `${prefix}-caption`, `text-kira-sm
  text-muted-foreground`, sentence case, no colon) then the icon. `TextTooltip` and the `sr-only` label go.
- Every pill block: visible caption `pillLabel(b.group)` (same testid) then an empty icon slot. Pills keep their own
  icons.
- Icon slot: `span class="inline-flex w-4 justify-center"` in every `dt` (icon inside for rows, empty and
  `aria-hidden` for pill blocks), so captions end at one x and icons centre on one x.
- Headline: no visible caption, as in Part 2 and Part 3 (verb and chip read as a sentence; open question 1). The
  action icon stays in col 1, its centre on the row icons' centre x.
- `execGlyphs.ts`: delete `SELF_EVIDENT`, `SELF_EVIDENT_SHAPES`, `captioned`. `ExecFields`: drop `TextTooltip`
  import.
- `dt` text lists in `approvals-exec.spec.ts` 42, 99 and `approvals-exec-order.spec.ts` 120 stay valid (same text,
  now visible).

### D4: outside-subset raw lines (`ExecRawLines.vue`)

- With notes (`notes?.size`): lines container becomes a grid `grid-cols-[minmax(0,max-content)_minmax(14rem,1fr)]
  @max-xl:grid-cols-[minmax(0,max-content)_auto] gap-x-3`; each line wrapper is `col-span-2 grid grid-cols-subgrid
  items-baseline`, testid `${prefix}-line`: raw line div (keeps hanging indent, ` \`), then `ExecNote`. Notes share
  one x right of the longest raw line.
- Without notes (classified raw view, curl): one column (`grid-cols-[minmax(0,1fr)]`), so the raw view keeps the full
  width. No 14rem reserved.
- Copy button stays outside the grid at the right.
- Classified card raw view (`ExecRawCommand` in the `ExecFields` slot, `col-span-2`): no notes, unchanged look.

### D5: what stays

No note text, no Go, no wire, no contract change. Fallback "Flag notes" row, verdict line, header, `ApiRequestView`,
`ExecValue` shapes, fold after 6 values, narrow popover behaviour (click, Enter, Escape) unchanged. i18n: no new key,
no removed key (band label keys now used visibly; `exec.note.label` still the trigger label); `check-catalog
--unused` stays green.

## Files (one implementer)

| File | Change |
|---|---|
| `packages/theme/src/components/KeyValueList.vue` | `columns: 'annotated'` variant (wide and `@max-xl` columns), comment on the `@container` need |
| `apps/kira-space/frontend/src/studio/approvals/ExecFields.vue` | `columns="annotated"`; dt caption + icon slot for every row and pill block; dd and line subgrids with `-line` testid; headline and slot `col-span-2`; drop `TextTooltip`, `captioned` |
| `apps/kira-space/frontend/src/studio/approvals/ExecNote.vue` | `col-start-2` on both roots, `pl-4` on the span, `justify-self-start` on the trigger; header comment |
| `apps/kira-space/frontend/src/studio/approvals/ExecRawLines.vue` | grid with notes column when notes exist, `-line` testid |
| `apps/kira-space/frontend/src/studio/approvals/execGlyphs.ts` | delete `SELF_EVIDENT`, `SELF_EVIDENT_SHAPES`, `captioned` |
| `apps/kira-space/tests/ui/studio/approvals-exec-layout.spec.ts` | see Tests |
| `apps/kira-space/tests/screenshots/studio/execReview.shot.ts` | no card change expected; `contains` strings now visible text, still match |
| `docs/ARCHITECTURE.md` 1478 | rewrite the layout sentences: three columns, notes column, every caption visible, `annotated` variant; drop `captioned` and the tooltip |

Frontend rules: `<script setup lang="ts">`, Tailwind utilities only, no scoped style, shadcn-vue `Popover`/`Button`
kept, container queries in CSS, no resize observer, no store, no query. Callers of `ExecFields`: `ExecBody.vue`,
`ExecResponseBody.vue` (unchanged; check the review card crops too).

## Tests (split at IPC boundary)

Backend half: no change. The wire is untouched; labels, groups and notes per field are pinned by the `cardOrder*`
flow checks, `TestFieldLabels` and `TestOutsideNotes`. Name this in the commit body.

UI half, `approvals-exec-layout.spec.ts`, geometry and testids only, never note text:

1. Keep: one value edge (`dockerRunMount`).
2. Replace the same-line gap test: for `dockerRunMount` (4 notes), `ghMerge` (3), `dockerRmForce` (1),
   `ade-git-exec` `ApprovalsService.List#worktreeRemove` (1), `dbmcp-exec` `outsideNotes` (2), `dbmcp-exec-cli`
   `outsideShortFlag` (2): every `-field-note` left x within 1px of the first; each note's first-line centre inside
   its line's value cell (`[data-testid="exec-approval-line"] > :first-child`); note left minus the max right of every
   value cell of the card ≥ 24.
3. Notes column width: `dockerRunMount` at the default viewport, each note box width ≥ 223 (14rem).
4. Labels visible: no `.sr-only` inside any `dt` of `-fields`; `exec-approval-caption` texts equal the `dt` texts:
   `dockerRunMount` (read the `dt` list from the page, then compare; count 5), `scale` `['Namespace', 'Replicas']`,
   `cardOrderKubectlGet` `['Selector', 'Scope', 'Output', 'Display']`, `ghMerge` `['Merge method', 'Effects']`,
   `dockerRmForce` `['Effects']`; each caption visible.
5. Key column: caption right edges within 1px; `dt .codicon` centre x within 1px of each other and of the headline
   action icon (`dockerRunMount`).
6. Narrow (560 wide, existing test): keep its popover checks; add every `-note-trigger` left x within 1px and trigger
   left ≥ max value cell right + 8.
7. Delete the tooltip test (no tooltip any more).
8. Keep: rw mount note on the `cache` line (selector still matches: line div holds `[data-shape="mount"]` and the note
   as children), outside, short flag, fallback row, header, raw toggle tests.

Existing specs that must pass unchanged: `approvals-exec.spec.ts`, `approvals-exec-order.spec.ts` (same-line pill
hint), `approvals-exec-cli.spec.ts`, `approvals-exec-input.spec.ts`, `approvals-exec-kept.spec.ts`,
`approvals-exec-review.spec.ts`, `ade-v2-git-exec.spec.ts`, `console-explain.spec.ts`. Run them and the layout spec
once near phase end. Visual baselines: PR CI.

## Crops for the owner

`bun run screenshots -- execReview --workers=1` (`bash scripts/setup.sh` first if bindings are missing); convert every
`screenshots/crop/exec-review-*.webp` to png into
`/tmp/claude-0/-home-user-kira-space/ea76eb03-3162-5100-9920-24a358a68259/scratchpad/p795d/`; open each with Read.
Acceptance by looking, every card: notes of a card start at one x with a visible gutter right of the widest value;
no note between a value and the next value; every row and pill block shows its label; captions end at one x, icons
on one x; narrow card triggers in one column; nothing clipped at 1024 or 560 wide. Fix and reshoot until all pass.
Commit body names the crops viewed. Orchestrator shows the owner the p795c/p795d pairs for docker-run,
docker-run-narrow, docker-rm-force, kubectl-outside-notes, outside-short-flag, gh-merge, kubectl-get.

## Commits

1. `feat(theme): KeyValueList annotated columns`.
2. `feat(approvals): exec notes in one aligned column, labels back` (ExecFields, ExecNote, ExecRawLines,
   execGlyphs).
3. `test: exec card notes column and visible labels`.
4. `test(screenshots): exec review notes column crops` (only if the shot file changes; else crops are viewed, not
   committed).
5. `docs: architecture exec card notes column (P795 Part 4)`, then the SPEC Result.

Checks per commit: `bun run typecheck`, `bun run lint` (check-ui-primitives U113, check-class-conflicts,
`check-catalog --unused`, knip for the deleted `captioned`). Hook green on every commit; no `--no-verify`.

## Full run

The chapter's non-UI full run was started on the Part 3 head (`662a67eec`). Part 4 changes frontend and theme code
that typecheck, lint and package tests cover, so that run does not count: after Part 4 lands, rerun the whole non-UI
full run on the Part 4 head, then show the owner the crops before any review.

## Open owner questions (defaults taken if no answer)

1. Headline (`run alpine`, `pr merge #12`): no visible caption, as in Part 2. Add an "Action" caption (and subject
   captions) in the key column? Default: no caption.
2. A note-less value line stays in the command column (strict columns). Let a long note-less value (long command,
   endpoint) run into the notes column to wrap less? Default: strict columns.
3. Gutter between command and notes: 28px whitespace. Add a thin vertical rule at the notes column? Default: no rule.
4. Narrow cards: popover triggers in one column right after the widest value. Stack the note under its value instead
   (text visible, no popover)? Default: popover column.
