# P814 Part 2: dedupe frontend

Row: entries of `scripts/dedup/testdata/confirmed.json` with `area` `frontend`: 12 P812, 5 P807
(17). Ledger estimate net 654 lines, risk up to med. Sources: `plans/P812-ledger.md`,
`plans/P807-ledger.md`, refute text in `scripts/dedup/testdata/sweep/verdicts/X*.jsonl` and
`scripts/dedup/testdata/verdicts/H0xx.refute.json`.

Roles: one Sonnet implementer, sequential, commit groups §3 in order. No planner step left. Plan
base: `ba1231bbf` (P813 result landed). Part 1 (`P814-part1.md`) may run as a parallel stream (§3).

## 0. Rules for the implementer

- Behaviour stays: same DOM, testids, i18n keys, classes, emitted events, store state shape seen by
  callers. Where this plan names a caveat, read both bodies before editing and keep it.
- Test code keeps every assertion and every mocked channel and response. A shared fixture may move
  a mock, never drop or reorder one where order matters (relaunch `control` arrays: keep order).
- Contract goldens in `apps/kira-space/tests/contract/*.json` stay byte-identical. Never run
  `KIRA_CONTRACT=write`. Run `git diff --exit-code apps/kira-space/tests/contract` per commit.
- Frontend rules (CLAUDE.md): new component `<script setup lang="ts">`, Composition API only, no
  scoped `<style>`, Tailwind utilities only (copy existing class strings verbatim). Primitives stay
  the shadcn-vue ones the members already use. Shared client state stays in Pinia, one store one
  concern; the ADE panel width joins the layout store because it is the same concern (persisted
  panel layout over one IPC pair). Debounce stays VueUse `useDebounceFn`. Server state stays on
  TanStack Query (`ResourceList` takes the members' existing query objects).
- Index rule (CLAUDE.md "Capability index"): every commit that adds, moves, renames or removes a
  symbol runs `bun run dup:map:refresh` and stages `scripts/dedup/testdata/index/` in the same
  commit. Label each new helper with `bun run dup:map:refresh --set '<file>#<name>' --label <l>
  --desc <text> --generic|--feature` (labels §5; every verb and object is in
  `scripts/dedup/vocabulary.json`). Finish each commit with `bun run dup:index --check` printing
  `index fresh`. Never edit index files by hand.
- Fresh worktree: `bun run setup` before typecheck (DEV_ENVIRONMENT).
- Fast checks per commit: `bun run typecheck`, `bun run lint`, `bun run lint:dead` (knip flags a
  removed export left imported or a new export unused). No new unit tests.
- Commit messages Conventional Commits, scopes in §3. No `--no-verify`. No push.

## 1. Discovery record

CodeGraph (`codegraph_explore`, projectPath this worktree) opened: `useLayoutStore` (layout.ts:16:
`applyRemote`, `hydrateLayout`, `mergePatch`, `applyLocal`, `patchLayout`), `useAdeLayoutStore`
(adeLayout.ts), `AdePanelPane`, `main.ts` wiring, `useModeStore`, `hydrateThenSubscribe`,
`hydrateSettings`/`applySettings`, `initKeepAwake`, `hydrateRelayPrompts`, `hydrateMobileAccess`,
`createRevealExpiry`, curl `dropRevealed`, variables `clearRevealed`/`forgetRevealed`/
`clearRevealedHistory`, `useInlineEdit` (14 callers, 7 views), `InlineValueInput`,
`SecretCellInput`, `DbQueryBody`, `DbExemptionBody` (kinds.ts:414, :432 only callers),
`useStepMoves`, `AdeStepMenu`, `AdeStepMover`, board `stepEntries` (menu.ts:138, different model,
not a member), `reuseOrOpenRepoDiffTab` (repoTabs.ts:105), `openRepoWorkingReviewTab` (:234),
`evictPreviewCohort` (createTabsStore.ts:280), `defaultRepoDiffTabState`, `ImageList`,
`VolumeList`, `NetworkList`, `DockerPanel` (sole caller), `CodeTextEditor`, `PromptEditor`,
`AdeStepManualFields`, `AdeStepScriptFields`, `AdeStepAgentFields`, `FieldError`,
`dbOp`/`unmaskedOps` (tests/ui/support/dbOps.ts), `openPrivacyTab` (privacyTab.ts:62),
`ConnectionSummary` schema. Test helpers under `tests/ui` are partly unindexed; those were read by
line from the members' cited ranges and `rg`.

`bun run dup:find` per planned helper:

| Planned helper | Hits |
| --- | --- |
| `openConnectionTab` | `openPrivacyTab` (privacyTab.ts:62, same shape: folded in, §2), mask-review `open` (stays, own draft builder over `openPrivacyTab`) |
| `gitOp` | `opRecord`×3, visual `op` (members), `dbOp` (sibling in same file) |
| `ResourceList` | none in packages/docker-ui; `ContainerList` differs (grouping, actions), not a member |
| `useMonacoTextEditor` | `MonacoDiff`, `useReadonlyFileViewer.createEditor`, `MonacoHost` (different editors, not members) |
| `stepRadio` | board `stepEntries` (TaskMenuEntry/cmd model, not MenuItem): stays |
| `rehydrator` | `hydrateThenSubscribe` (wrapped), Go `Subscribe`s (other layer) |
| `AdeStepOutsideVarsError` | none |
| `customScript`/`scriptCollection` | members only |
| `readPayload`/`readSnapshot` | engineFixture inline read shape :89-105 (reused), storage `readPayload` (Go, unrelated) |

## 2. Entries

### G1 layout store

**C-d4af29e7** (P807 net 22, med; H016 upheld). Fold `state/adeLayout.ts useAdeLayoutStore` into
`state/layout.ts useLayoutStore`:
- `const adeWidth = ref(0)` (0 = list at 400px), outside the `reactive<Layout>` state (shared
  `Layout` zod lacks `panel.ade`; Space-only leaf).
- Local types: `type AdeLayoutPatch = LayoutPatch & { panel?: { ade?: { width?: number } } }` and
  `type AdeLayoutSlice = { panel: { ade?: { width?: number } } }`. `pendingPatch`, `mergePatch`,
  `applyLocal`, `patchLayout` take `AdeLayoutPatch`; the `control.layoutSet` call casts
  `as LayoutPatch`, as adeLayout.ts:25 does today.
- `mergePatch` adds `ade: { ...a.panel?.ade, ...b.panel?.ade }` under `panel`. `applyLocal` sets
  `adeWidth.value = patch.panel.ade.width` when defined. `applyRemote` sets
  `adeWidth.value = (layout as unknown as AdeLayoutSlice).panel.ade?.width ?? 0` before its
  `applyLocal(pendingPatch)`, so a pending drag wins over the echo (fixes the echo bug the old
  store had).
- `setAdeWidth(w)` = `patchLayout({ panel: { ade: { width: w } } })`. Debounce becomes the shared
  `flushWrite` (same `TIMING.persist`).
- Return `adeWidth`, `setAdeWidth`. Delete `adeLayout.ts`.
- `ade/v2/panel/AdePanelPane.vue` (:9, :16): `useLayoutStore()`, `layout.adeWidth`,
  `layout.setAdeWidth`.
- `main.ts`: drop the import (:24), `useAdeLayoutStore(pinia)` (:75) and `adeLayoutStore.hydrate()`
  (:128); `hydrateLayout` already runs and now covers the width. A window that never shows the ADE
  panel (proof, Studio) holds an unused width: harmless.
- Only references: those three files (`rg adeLayout` confirmed). `useModeStore` member stays (own
  concern).

Risk: med. A missed `mergePatch` leaf drops a width write; check by dragging in the targeted spec.

**C-ade71bbe** (P807 net 5, low; H015 weakened). After C-d4af29e7. Add to
`packages/workbench/src/state/hydrateThenSubscribe.ts`:

```ts
/** Re-hydrates on each call: drops the previous subscription first, then hydrates afresh. */
export function rehydrator<T>(opts: HydrateOptions<T>): () => Promise<void>
```

`HydrateOptions<T>` is the existing options type of `hydrateThenSubscribe` (export it if
unexported). Closure: `current?.(); current = null; current = await hydrateThenSubscribe(opts);`.
The null before awaiting matters: a throw mid-await must not leave the stale unsubscribe to be
called twice. Apply to `layout.hydrateLayout` (:43-53, becomes `const hydrateLayout =
rehydrator({...})`), `settings.hydrateSettings` (:65, :74-83; `applySettings` is a hoisted
function, safe to reference), `keepAwake.initKeepAwake` (:14-28), `gitCredential.hydrateRelayPrompts`
(:12-24). Exported names and call signatures stay. `mobileAccess` excluded (three parallel
subscriptions with error aggregation). `adeLayout.hydrate` gone with C-d4af29e7.

### G2 small state and input helpers

**C-92207c83** (P807 net 2, low; H026 weakened). `studio/api/state/revealExpiry.ts
createRevealExpiry`: add `drop(key)` (delete `map[key]`, then `clear(key)`), and `clearAll()`
also deletes every key of the map. `clear(key)` unchanged (`schedule` re-arms through it). Update
the doc comment. Then: curl.ts `dropRevealed` (:174-179) becomes `revealedSecretValuesExpiry.clearAll()`
inlined at its 3 callers, or a one-line wrapper if a caller is exported API; variables.ts
`clearRevealed` (:336-339) and `clearRevealedHistory` (:383-386) call `clearAll()`, `forgetRevealed`
(:341-344) calls `drop(id)`. Exported store method names stay. Check `clearAll` callers that rely
on keys surviving (none today; verify with `rg clearAll`).

**C-276dff46** (P807 net 1, low; H017 weakened). `packages/workbench/src/behaviour/inlineEdit.ts`:
`InlineEditOptions.trim?: boolean` (doc: "default true; false commits the text as typed, a
secret"); `onCommit` uses `opts.trim === false ? text.value : text.value.trim()`. 14 callers keep
the default. `studio/api/SecretCellInput.vue` adopts it:
`useInlineEdit({ source: () => '', commit: (v) => emit('commit', v), cancel: () => emit('cancel'),
once: true, trim: false })`; `SecretInput` binds `:model-value="edit.text.value"
@update:model-value="edit.onInput"`; box keeps `@click.stop`, `@focusout` guard (relatedTarget
inside box returns early, else `edit.onCommit()`), `@keydown="edit.onKeydown"` plus
`@keydown.esc.stop` (Esc must not reach the matrix). Blank cancels (`allowEmpty` unset), as now.
`useFocusOnMount` stays. Behaviour delta: Enter during IME composition no longer commits (matches
`InlineValueInput`); state it in the commit body.

### G3 component merges

**F-67074a2d** (net 30, low; X010 upheld). `studio/approvals/DbQueryBody.vue` absorbs
`DbExemptionBody.vue`: `payload` parses with `props.item.kind === 'db.exemption' ?
dbExemptionPayloadSchema : dbQueryPayloadSchema` (confirm the exact kind string at kinds.ts:432);
`DbRequestView` gets `:statement-testid="item.kind === 'db.exemption' ? 'db-mcp-exemption-body' :
undefined"` (undefined keeps the component's default). kinds.ts :432 points at `DbQueryBody`;
drop the `DbExemptionBody` import (:25); delete the file. Both schemas carry the fields read
(X010).

**S-fd5deaf8** (net 8, low; X007 upheld). New `ade/v2/workflows/inspector/AdeStepOutsideVarsError.vue`:
props `{ outsideRepo: boolean; text: string }`, `show = computed(() => props.outsideRepo &&
usesRepoTokens(props.text))`, renders `<FieldError v-if="show"><span
data-testid="ade-wf-step-outside-vars-error">…same t() call…</span></FieldError>`. Manual (:55-62,
`text=step.prompt`), Script (:39-46, `text=step.command`), Agent (:116-123, `text=step.prompt`)
use it inside the same `<Field>`. Drop each `outsideVars` computed and now-unused `computed`
imports (Manual :6, Script :5; Agent keeps `computed`). Script's `workflowForm` import shrinks to
the two token constants.

**S-d337a9a7** (net 11, low; X008 upheld). `ade/v2/panel/useStepMoves.ts` gains
`stepRadio(testIdPrefix: string, opts: { lockWhenLive?: boolean } = {}): ComputedRef<MenuItem>`
(type import from `@workbench/state/contextMenu`), returned from `useStepMoves`. Builds the radio
item exactly as both members: `id: 'step'`, `value: options[at]?.id ?? null`, option `testId:
\`${testIdPrefix}${o.id}\``, `disabled: (opts.lockWhenLive && live.value) || o.skipped`, hint
`common.skipped.status` when skipped, `run: () => move(o.id)`. `AdeStepMover` uses
`stepRadio('ade-step-option-')` (no lock) as its only item; `AdeStepMenu` uses
`stepRadio('ade-row-step-option-', { lockWhenLive: true })` after its label/back/next/separator
items. Board `stepEntries` stays (other model).

**S-82e714fe** (net 55, low; X008 upheld). New `packages/docker-ui/src/components/ResourceList.vue`,
`<script setup lang="ts" generic="R extends { key: string }">`, props: `query` (the TanStack query
object, typed as `QueryState` needs it), `rows: R[]`, `kind: 'image' | 'volume' | 'network'`,
`icon: string`, `idOf: (r: R) => string`, `scrollKey: string`, `testid: string`, `emptyTitle:
string`, `emptyHint?: string`. It owns `useDockerUiStore`, `open` (`ui.select({ kind, id:
idOf(row) })`), `QueryState`/`EmptyState` (`fill`, `docker-list-empty`, icon, title, description =
`emptyHint`), `VirtualList` (`keep-scroll-key`, testid, select/open), and the row chrome
(rowVariants tree + selected, `group/row h-full gap-1.5`, rowIndent(0), `docker-row`, `data-id`,
role, aria-selected, nav, click, leading `CodiconIcon` size 13). Slot `#row="{ row }"` renders the
cells after the icon. Members keep their `rows` computed and search/sort, compute title/hint with
the same i18n keys (`ui.search.trim()` branches; Network passes `undefined` hint when not
searching), and pass their cells in the slot verbatim (Image: title, `+N`, dangling `Identifier`,
containers, `formatBytes` size). Keep the biome-ignore comment on the row div. `DockerPanel`
unchanged.

**S-b2be6d15** (net 55, med; X010 upheld). New `packages/workbench/src/editor/useMonacoTextEditor.ts`:

```ts
export function useMonacoTextEditor(
  root: Ref<HTMLElement | null>,
  text: Ref<string>,
  opts: {
    language: () => string;
    readonly: () => boolean | undefined;
    options?: editor.IStandaloneEditorConstructionOptions;
    onReady?: (m: MonacoModule, e: Editor, model: Model) => void;
    paint: (m: MonacoModule, model: Model) => void;
  },
): { ready: Ref<boolean>; editor: () => Editor | null; repaint: () => void }
```

Owns: `onMounted` load (bail if `root` gone), `createModel(text, language())`, `create` with the
common options (theme, `automaticLayout`, readOnly/domReadOnly, minimap off, no scroll beyond,
`wordWrap: 'on'`, folding/glyphMargin off, `renderLineHighlight: 'none'`, `occurrencesHighlight:
'off'`, `quickSuggestions: false`, padding 8/8) spread under `opts.options`; the WebKit Select
All/Undo/Redo `onKeyDown` with its comment; `onDidChangeContent` sync with `applyingExternal`;
`syncDebugText` (`data-kira-editor-text` under `__KIRA_DEBUG_HOOKS__`); `ready = true`, `paint`,
`syncDebugText` after `onReady`; `onUnmounted` dispose and null; the external-write `watch(text)`
as one undoable edit; the readonly watch. `CodeTextEditor`: `options` = ariaLabel, `autoIndent:
'none'` (keep its comment), `fixedOverflowWidgets`, `overflowWidgetsDomNode`; `onReady` sets
`tabSize: 2, insertSpaces: true` on the model (before create today: model options do not affect
construction, so setting them in `onReady` is equivalent; if typecheck or spec shows otherwise,
add an `onModel` hook run before `create`) and adds the save/submit commands; `paint` =
`paintProblem`; `watch(() => props.problem, repaint)`. `PromptEditor`: language `'plaintext'`,
`options` = the three `autoClosing`/`autoSurround: 'never'`; `paint` = `paintProblems`;
`defineExpose.insert` uses `editor()`. Templates unchanged.

Risk: med. Order inside mount must stay: model, editor, keydown, commands, content listener,
ready, paint, debug text.

### G4 tabs

**S-7b95b72e** (net 18, med; X001 weakened the 6-site variant, X004 upheld this one).
`state/repoTabs.ts reuseOrOpenRepoDiffTab` gains `working?: { branchId: string }`. With `working`
set: match predicate is `(workspace, path) && asRepoDiffTab(t)?.state.working?.branchId ===
working.branchId` (as :242-247 now); new-tab state passes `{ branchId }` as the third
`defaultRepoDiffTabState` argument. `openRepoWorkingReviewTab` (:234-270) becomes one call with
`left: \`working-head:${branchId}\``, `right: \`working:${branchId}\``, labels `HEAD` /
`t('space.ade.review.working.right.label')`, `review: null`, `pinned`, `working: { branchId }`.
Public signatures of all four `open*` functions stay; callers and unit specs unchanged (the
weakened variant that rewrote call sites is not taken). Behaviour delta (med, named by X004): a
non-pinned reuse of a preview working tab now runs `evictPreviewCohort(workspaceId, existing.id)`
before activate, as commit and review diffs already do; state it in the commit body.

### G5 test fixtures

**S-4d0cbb5c** (net 145, low; X010 upheld). `tests/ui/studio/support/dockerFixture.ts`: export
`type Json`; widen `containerDetail(c: Json, extra: Json = {})` with `extra` spread last; fold
`containerDetailBare` and `containerDetailWithSecret` into `containerDetail` calls with `extra`
(read all three bodies first; keep every field each produced). Members: docker-disk.spec.ts
`container` (:35-52) becomes `container(id, name, 'running', extra)`, `detail` (:54) becomes
`containerDetail`; docker-edit.spec.ts `row` (:42) and copy-wording-docker-automations.spec.ts `row`
(:42) become `container(...)`; copy-coverage-docker-automations.spec.ts `container` (:50) and
`detail` (:105) likewise. Drop the local `Json` aliases. Other importers of dockerFixture (12
files incl. perf, screenshots) compile unchanged; typecheck proves it.

**S-5b28e4f3** (net 95, low; X010 upheld). `tests/ui/studio/support/engineFixture.ts
connectionSummary` (:109) widens `database`/`username` to `string | null`. `redisFixture.ts
redisConnectionSummary` (:54-94) and `s3Fixture.ts summary` (:40-76) return
`connectionSummary(kind, port, …)`; connections.spec.ts `summary` (:14) builds on it with its
`over` spread last. Field-by-field diff before replacing (X010: differ only in
kind/port/database/username/id/name/color). No import cycle (engineFixture imports no fixture).

**S-2e7de109** (net 35, low; X010 upheld). engineFixture.ts gains `readPayload(connectionId, path,
filter: string | null = null, pageSize = 100)` and `readSnapshot(connectionId, path, page, filter?)`
built from its inline shape (:89-105, which then calls them). Members: postgresFixture
`compositePkConnectAndOpen` (:369), grid-commit-in-flight `portFor` (:51), redis-edit `readOf`
(:28), cell-editor `tableReadsFor` (:76), grid-lost-ack `reloaded` (:89), grid-filter-by-value
`read`. Each keeps its own rows/page values; only the envelope moves.

**S-56554894** (net 85, low; X010 upheld). New `tests/ui/studio/support/connectionForm.ts`:
`FILE`, `dlg`, `list()`, `view()`, `export type Relaunch`, `export async function
openConnectionTab(relaunch, file: { text: string; value: unknown }, tab = 'mcp', extra:
ControlSnapshot[] = []): Promise<{ page; control }>`: control `[connectionsList, connectionConfigView,
connectionConfigFile (contract `connection-form` `file#read` with file/id/text), connectionConfigForm
{ problem: null, text, value }, ...extra]` in that order, right-click `Local`, `menu-item-edit`,
expect dialog visible, click `connection-tab-${tab}`. Each of the 8 members keeps its own YAML
text/value builder and post-open steps; one that needs `control` destructures it. Members:
dbmcp-review-mode `openTab` (:24), connection-mcp-tables `open` (:19), connection-explain-threshold
`open` (:22), connection-throttle `open` (:25), connection-mcp-masked `openTab` (:21),
connection-mcp-expensive `openMcpTab` (:39), connection-mcp-timeout `openTimeoutTab` (:43),
connection-mcp-access `open` (:32). Read each member's tail first: tab testid and any extra
channel must match. Also rebuild `privacyTab.ts openPrivacyTab` on it (`tab 'privacy'`, extra =
its two mask-review channels, same order) and import `Relaunch`/`FILE`/`list`/`view` from
connectionForm.ts; `openPrivacyTab` keeps its name and return (page).

**S-7410a22c** (net 45, low; X009 upheld). `tests/ui/support/dbOps.ts` gains `gitOp(record)`:
Space git-op defaults (`category`/`module` `'git'`, `trigger 'user'`, `source 'Kira Space'`,
`repoRoot '/work/alpha'`, `repoName 'alpha'`, `subject`/`taskId`/`parentId` `''`, `background
false`, `repeat 1`, `steps []`, `stepsDropped 0`, `error null`, `cancellable: record.status ===
'running'`) spread under `record`. Members: ade-v2-agent-ops `opRecord` (:15), operations
`opRecord` (:12), running-ops-status `opRecord` (:8), list-keyboard `opRecord` (:42), visual
operations `op` (:8). Each passes only fields that differ from the defaults; field-by-field diff
first. ade-v2-agent-ops (running, not cancellable) must pass `cancellable: false`. Visual suite
already imports `../ui/support/dbOps`.

**S-6e99ab6c** (net 22, low; X010 upheld). `tests/unit/ade-v2-board-parity.spec.ts`: extract
`releaseTask(run)` returning `{ t, b, p }` from the shared setup of `needsFor` (:470-489) and
`actionFor` (:503-533); `mkRun` overrides spread over defaults. Existing spec refactor, no new
case.

**S-a9ea6eba** (net 20, low; X009 upheld). New
`packages/workbench/src/testing/ui/scenarios/scriptFixtures.ts` with `NOW`, `customScript(id,
collection, sortOrder)` and `scriptCollection(name, sortOrder)`, moved from the byte-identical
blocks in `automationsLifecycle.ts` (:18-40) and `automationsOrder.ts` (:14-36). No glob loader
reads the folder (X009), so a non-scenario module is safe.

## 3. Order and commits

Sequential, one implementer. One commit per bullet, each with index refresh.

1. `refactor(frontend): fold ADE width into layout store`: C-d4af29e7.
2. `refactor(workbench): rehydrator for hydrate-then-subscribe stores`: C-ade71bbe.
3. `refactor(frontend): reveal expiry drop and clearAll`: C-92207c83.
4. `refactor(workbench): inline edit trim option for secret cells`: C-276dff46.
5. `refactor(frontend): approval body and step field merges`: F-67074a2d, S-fd5deaf8, S-d337a9a7.
6. `refactor(docker-ui): ResourceList`: S-82e714fe.
7. `refactor(workbench): useMonacoTextEditor`: S-b2be6d15.
8. `refactor(frontend): working review tab via reuseOrOpenRepoDiffTab`: S-7b95b72e.
9. `test(ui): shared docker, connection summary and read fixtures`: S-4d0cbb5c, S-5b28e4f3,
   S-2e7de109.
10. `test(ui): openConnectionTab and gitOp`: S-56554894, S-7410a22c.
11. `test: board parity and script scenario fixtures`: S-6e99ab6c, S-a9ea6eba.

Counts: 17 entries, 17 implemented; no refusal (two partial: §6).

Streams inside Part 2: not used. Commits are small, 1-2 depend on order, and every commit
rewrites `scripts/dedup/testdata/index/`.

Part 1 versus Part 2: independent; see `P814-part1.md` §3 for the stream split and the index
conflict rule (regenerate with `bun run dup:map:refresh`, check fresh, stop on any other conflict).

## 4. Tests

Per commit: `bun run typecheck`, `bun run lint`, `bun run lint:dead`, `git diff --exit-code
apps/kira-space/tests/contract`. Targeted, once per group (build bundle first: `bun run
build:test`; then `npx playwright test --config=apps/kira-space/playwright.config.ts --project=ui
<specs>`):

- 1, 2: `bun run test:unit -- hydrate-then-subscribe`; ui `ade-v2-panel.spec.ts` (ADE width drag
  and restore), plus specs touching settings, keep-awake and git credential prompts found by `rg
  'keepAwake|relay-prompt|settings-' apps/kira-space/tests/ui -l` (run only those files).
- 3: `bun run test:unit -- api-variables-reveal-grace-expiry`; ui `secret-reveal.spec.ts`.
- 4: ui `api-variables-matrix.spec.ts`, `api-config-files.spec.ts`, `secret-reveal.spec.ts`.
- 5: ui `ade-v2-panel.spec.ts`, `ade-v2-row-actions.spec.ts`, `ade-v2-artifacts.spec.ts`,
  `ade-v2-links-strip.spec.ts` (step options), `ade-v2-workflows.spec.ts` (inspector),
  approvals specs found by `rg 'db.exemption|exemption' apps/kira-space/tests/ui -l`. No UI spec
  asserts `db-mcp-exemption-body` or `ade-wf-step-outside-vars-error`; typecheck plus PR CI cover
  them.
- 6: ui `studio/docker-module.spec.ts`, `studio/list-keyboard-docker.spec.ts`,
  `studio/module-state.spec.ts`, `studio/consistency-docker-automations.spec.ts`.
- 7: ui `ade-v2-workflows.spec.ts`, `ade-v2-run.spec.ts`, `settings-llm-prompts.spec.ts`, plus
  `rg 'data-kira-editor-text|editorText' apps/kira-space/tests/ui -l` files.
- 8: `bun run test:unit -- repo-tab-slots repo-review-diff-tab`; ui specs found by `rg
  'working-review|review-working' apps/kira-space/tests/ui -l`.
- 9: every spec importing dockerFixture under `tests/ui` (12 listed by `rg -l
  support/dockerFixture apps/kira-space/tests/ui`), `studio/connections.spec.ts`, redis and s3
  specs, the six read members' specs.
- 10: the 8 connection members, `studio/connection-privacy.spec.ts`,
  `studio/connection-mask-review.spec.ts`, `operations.spec.ts`, `running-ops-status.spec.ts`,
  `list-keyboard.spec.ts`, `ade-v2-agent-ops.spec.ts`. Visual `operations.spec.ts` and visual
  `connection-privacy.spec.ts` run in PR CI (UI suite); typecheck covers them here.
- 11: `bun run test:unit -- ade-v2-board-parity`; ui `automations-lifecycle.spec.ts`,
  `automations-order.spec.ts`, `studio/script-order.spec.ts`.

Phase end, once: `bun run typecheck`, `bun run lint`, `bun run lint:dead`, `bun run test:unit`,
site and package tests per DEV_ENVIRONMENT (`bun run typecheck:site`, package test scripts),
`bun run dup:index --check`. Full UI, visual, ui-timing and screenshot suites run in PR CI, not
here. Assertion check: `rtk bypass git diff ba1231bbf -- 'apps/kira-space/tests' 'packages/*/src/testing'
| grep -cE '^-.*expect\('` versus `^+`; every removed line maps to a moved one.

## 5. Index labels

`--feature` unless noted: `useLayoutStore` keeps persist.setting.panel-layout (desc gains "and ADE
panel width"); `rehydrator` `--generic` subscribe.subscription.rehydrate ("Returns a re-hydrate
call that drops the previous subscription, then hydrates and subscribes again");
`AdeStepOutsideVarsError` render.error.outside-repo-vars; `stepRadio` build.menu.step-radio;
`ResourceList` render.list.docker-resource; `useMonacoTextEditor` `--generic`
render.editor.monaco-text ("Mounts a Monaco text editor bound two-way to a ref with markers and
readonly"); `openConnectionTab` open.dialog.connection-tab; `gitOp` build.fixture.git-op;
`readPayload` build.fixture.read-payload; `readSnapshot` build.snapshot.read-port; `releaseTask`
build.fixture.release-task; `customScript` build.fixture.custom-script; `scriptCollection`
build.fixture.script-collection. Widened helpers (`containerDetail`, `connectionSummary`,
`reuseOrOpenRepoDiffTab`, `createRevealExpiry`, `useInlineEdit`, `DbQueryBody`) keep their labels;
refresh rehashes them; update a description only where it now lies. Descriptions one line, at
most 120 chars.

## 6. Refused and left out

- C-ade71bbe: `mobileAccess` stays (three subscriptions, aggregated errors); the P807 suggestion of
  a new spec case is not taken (no new unit tests rule).
- S-7b95b72e: the weakened variant (X001) that also routed `openRepoCommitDiffTab` and
  `openRepoReviewDiffTab` call sites through option objects is not taken: net about zero and grows
  unit specs.
- S-d337a9a7: board `stepEntries` stays (TaskMenuEntry model).
- S-56554894: `connection-mask-review` `open` and `connection-form`/`connection-lifecycle` `open`
  are not members (own flows); they stay unless they already call `openPrivacyTab`.
- C-276dff46 kept despite net ~1: one inline-edit code path for both cell editors. If the IME
  delta or the Esc stop cannot be kept with the trim option alone, revert the entry and record it
  here as refused rather than widening `useInlineEdit` further.
- No new unit tests; no contract golden rewrite.
