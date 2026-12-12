# P887 Part 1: Playbooks

Base: batch base `9b921a6e9` (`plans/batch-P885-P888.md`), stream C, worktree
`.claude/worktrees/v0336-c`, branch `stream/v0.3.36-p887a`. Planned against `dbf661856`. Paths under
`apps/kira-space/` unless rooted.

Owner 2026-12-12: a workflow becomes a markdown playbook the orchestrator reads and follows by
judgment. Kira stores, lists, imports and edits it; it never runs, checks or applies it. Standing
simplicity rule: each decision below names what was deleted or avoided.

Batch contract binds this plan, unchanged: `workflow.pick` (B) records the name verbatim, no lookup;
playbook id is the file stem in `<home>/config/workflows`, name is its title; `resolveWorkflowRef` and
`deps.Workflows.Get/List` keep serving the old engine and `create_task` until P889; no llmprompts,
harness, `state` or task file change. No deviation.

## Findings

- Workflow store: `adeflow.Reader` (`internal/adeflow/reader.go:21`) over one
  `configfs.Folder[adewire.Workflow]` (`Ext: ".yaml"`, `Name: fileNamePattern`, `Projection` =
  `TableProjection` folder `workflows`). `Folder.List` (`internal/configfs/folder.go:66`) forgets every
  projection row whose file it did not list, so a second folder over the same dir must not share that
  projection.
- `Folder.visible` and `configfs.relevantEvent` (`watch.go:54`) filter by `Ext` and skip `AGENTS.md`
  (`DocsFile`). A `.md` folder over the workflows dir therefore never sees the generated docs file and
  the `.yaml` folder never sees `.md` files. Two folders coexist with no code change in `configfs`.
- `Reader.Watch` watches `.yaml` only (`Folder.Watch` → `WatchDir(dir, ".yaml")`). `TaskBoard.Start`
  (`internal/ade/workflows.go:148`) wires it to `workflowsFileChanged` → `scheduleWorkflows` → the
  `adeTaskWorkflows` channel (desktop `readSignals.ts`, phone `mobile/api/events.ts`).
- `Reader.WriteDocs` writes `AGENTS.md` from `DocModel()` (`adeflow/options.go`); `configfs.DocModel`
  takes `Sections`.
- Import today: `AdeTaskService.ImportWorkflow` → `TaskBoard.ImportWorkflow` → `Reader.Import`
  (`writer.go:137`): absolute path, regular file, 1 MiB cap, stem = parsed id else slug of base name,
  refuses an existing target, copies YAML verbatim. Only caller in the UI: `AdeWorkflowsTab.vue`
  `runImport` (path input).
- New today: `NewWorkflow` → `Reader.New` (`writer.go:173`), one manual step, stem
  `freeStem(slug(name))`. UI caller: `AdeWorkflowsTab.vue` `createNew`, opens graph mode.
- Markdown parser in Go: `github.com/yuin/goldmark/v2` already in `go.mod`, used by
  `internal/proof/markdown.go` (AST walk, fenced code aware). No new dependency.
- Editor: `AdeYamlPane.vue` is the text editor of the Workflows and Steps tabs: `CodeTextEditor`
  (Monaco through `useMonacoTextEditor`, which attaches `attachModelEditKeys`, primitive
  `monaco-edit-keys`), `useGuardedDraft` (push-safe draft, baseHash, Reload/Overwrite), `SaveBar`,
  `SaveConflictAlert`, `useShortcut('form.save')`. `CodeTextEditor` already takes `language: 'markdown'`
  (`packages/workbench/src/editor/monacoLanguages.ts:17`).
- Graph editor: `AdeWorkflowEditor.vue` mode `graph | yaml`; graph pane `AdeWorkflowGraph.vue`
  (async, Vue Flow) with `AdeStepNode.vue`, `AdeEndNode.vue`, `AdeResultEdge.vue`,
  `board/workflowLayout.ts` (dagre), graph model `board/workflowGraph.ts`, step removal
  `useStepRemoval.ts`, draft store `state/adeWorkflowDraft.ts`, store field
  `adeWorkflowsUi.workflowMode`. `@vue-flow/core` and `@dagrejs/dagre` (root `package.json`) have no
  other importer (`studio/proof/diagramRender.ts` `layout: 'dagre'` is a mermaid option string;
  `copyCoverage.ts` only names the `vue-flow__` id prefix).
- `workflowGraph.ts` users outside the graph: only `adeWorkflowDraft.ts` (route, result and step
  mutations). Board progress, mobile and `stepBlocks.ts` do not use it (`stepBlocks.ts` imports
  `workflowForm.runsOnLabel`, kept).
- Step inspector `AdeStepInspector.vue` serves two hosts through `stepScope.ts`: `workflow` (graph
  only: step position, library link, overridden fields with Reset, Detach, Extra prompt, Save to
  library, skip, review implementer, result routes to step ids) and `library` (Steps tab Form,
  `AdeLibraryStepForm.vue`). Branches: `AdeStepInspector.vue` `library` prop and `!library` blocks,
  `inspector/AdeStepAdvanced.vue:85`, `AdeStepResults.vue:24`, `AdeStepReviewFields.vue:52`.
- Draft store actions reachable only from the graph or the `workflow` scope: `patchWorkflow`,
  `createStep`, `createFromLibrary`, `deleteStep`, `moveStepBy`, `makeStart`, `clear`, `detach`,
  `resetField`, `canSkip`, `selection`, `selectionKey` (grep of `draft.<action>` outside the store).
  Library Form keeps `open`, `edit`, `select`, `markSaved`, `step`, `patchStep`, `replaceStep`,
  `route`, `createResult`, `deleteResult`, `changeResult`, `draft`, `dirty`.
- Structured `SaveWorkflow` (`TaskBoard.SaveWorkflow` → `Reader.SaveRenaming`) has one UI caller, the
  graph, and is the fixture writer of engine flow tests (`flows/adeflow/helpers_test.go:77` and 19
  other sites in 9 files). `lint:dead:go` runs `deadcode -test`, so test callers keep it reachable.
- Mobile reads `/api/ade/workflows` (`usePhoneBoard.ts:118`) for task workflow names only. Additive
  `WorkflowsResult` field needs no route change.
- `configsync.syncableFile` (`internal/configsync/modules.go:71`) accepts only `*.yaml` in module
  `workflows`, so a shared `.md` playbook would never sync.
- Site shot `build-start-workflow` (`tests/screenshots/build/startTask.shot.ts:27-32`,
  `site/src/data/shots.ts:120`) shows the graph. Visual spec `tests/visual/ade-workflow-graph.spec.ts`
  plus snapshots. `known-open-items.md:349-350` name the graph baseline.

## Decisions

### Format

A playbook is one markdown file `<id>.md`. Conventions, all optional:

- `# Title`: first level-1 heading is the name; none means the stem.
- Text before the first `##`: purpose and general hints.
- `## Phase`: each level-2 heading is one suggested phase, in file order. Its body is the goal and
  free hints; `###` and deeper are hints inside the phase.
- `Done when: ...` line in a phase: its done criterion.
- `Status: <status name or id>` line in a phase: hint the orchestrator may apply with `status.set`.
  Kira never parses or applies it.

Kira parses only the name and the phase titles (goldmark AST, so a `##` line inside a fence or code
block is not a phase). Nothing is ever invalid except non-UTF-8 bytes (Problem line 0, "the playbook
is not UTF-8 text").

Avoided: front matter, a schema, required fields, per-phase ids, a `Goal:` label (the body is the
goal), status validation against the status list, a phase count minimum, a validate endpoint and a
"valid" indicator. The orchestrator reads the text; Kira needs only list labels.

### Storage

- `adeflow.Playbooks` (new `internal/adeflow/playbook.go`) over a second
  `configfs.Folder[adewire.Playbook]` on the same `Reader.Dir`: `Ext: ".md"`,
  `Name: ^[a-z0-9][a-z0-9_-]*\.md$`, `Projection: &memProjection{}` (the in-memory projection from
  `steps.go`). Built once by `func (r *Reader) Playbooks() *Playbooks` (sync.Once, like `folder()`), so
  no new `Deps` field and no `appwire` change.
- `List` drops files whose name fails the pattern (a `README.md` a user drops in is ignored, never
  half-listed).
- `Reader.List` fills `WorkflowsResult.Playbooks` (always non-nil), so `TaskBoard.Workflows`
  (`board_writes.go`) is untouched.
- `Reader.Watch` starts both folder watches and returns one stop that stops both.
- `Reader.WriteDocs` adds a `Playbooks` section to the folder's `AGENTS.md` (the conventions above),
  from `PlaybookDocModel()` in `playbook.go`.
- `configsync.syncableFile`: module `workflows` also accepts `*.md`.
- A playbook and a YAML workflow with one stem coexist (`foo.md`, `foo.yaml`): different files,
  converted ones share the id on purpose.

Avoided: a new folder or module, a SQL table or `config_last_valid` rows (nothing to fall back to:
never invalid), a rename-on-title-change with journal (the stem is fixed at create or import; title
edits only change the name), usage counts (`workflow.pick` is verbatim), delete (workflows have none
either; the file is removed on disk).

### Import

One method `ImportPlaybook {path}` replaces `ImportWorkflow`:

- Preamble moves from `Reader.Import` (absolute, regular file, 1 MiB, readable).
- `.md`: copied verbatim; stem `slug(base name, "playbook")`.
- `.yaml` / `.yml`: parsed with `ParseWith(src, r.lookup())` (library references resolve); a parse
  error refuses with "fix line N of the workflow first: <message>"; stem = workflow id; text =
  `WorkflowToPlaybook(wf)`.
- Any other extension refuses. An existing `<stem>.md` refuses ("<stem>.md already exists").
- The Workflows tab's "Convert to playbook" on a YAML entry calls the same method with
  `WorkflowEntry.Path`. No second endpoint.

`WorkflowToPlaybook(wf adewire.Workflow) []byte`, exact output (contract fixes it):

```
# <wf.Name>

Imported from the workflow `<wf.ID>`. Follow the phases in order unless the work calls for another path.

## <step.Name>

<body>

Done when: <ok result descriptions joined by "; ">   (line only when one is non-empty)
Status: <step.Status>                                 (line only when set)
Optional.                                             (line only for skip: true)
```

Body per kind: agent: `prompt`, then a blank line and `promptExtra` when set; manual with session:
its prompt, else "Work on this phase with the user."; script: "Run:" and the command in a fence one
backtick longer than its longest backtick run; review: "Review the work so far and send findings
back.". Placeholders (`{branch}`) stay verbatim. Status is the status id as stored (see Owner-pending
defaults 3).

Avoided: automatic conversion at start (a deleted `.md` would reappear while the YAML exists; P889
runs this same function as its migration when YAML stops loading), keeping the verbatim YAML copy
import (the engine it serves goes in P889; nothing new should target it).

### New

`NewPlaybook {name}` replaces `NewWorkflow`: stem `freeStem(slug(name, "playbook"))` checked against
`.md` files, text:

```
# <name>

What this playbook is for and when to use it.

## First phase

What to do and why.

Done when: the outcome that ends this phase.
```

### Editor

- `AdeYamlPane.vue` becomes `AdeFilePane.vue` with `kind: 'step' | 'workflow' | 'playbook'`. A per-kind
  table holds the read query, save mutation, optional validate mutation, Monaco language and aria key.
  Playbook: `language="markdown"`, no validate, no valid/error line (entry `error` still shows through
  `ConfigFileProblem`). Same draft guard, SaveBar, conflict alert, Cmd/Ctrl+S, Monaco edit keys.
- `AdeWorkflowEditor.vue` loses the mode tabs and the async graph import: header with Copy (copies the
  file text, label "Copy"), `ConfigFileProblem`, `AdeFilePane`; plus "Convert to playbook" for a YAML
  entry (off with a tooltip when `<stem>.md` is listed or the entry has an error).
- `AdeWorkflowsTab.vue`: list section "Playbooks" (name, phase titles joined by ` › `), then section
  "Workflows (old engine)" with the YAML entries as today, hidden when empty. Selection stays
  `wfUi.workflowFile` (file name; `.md` vs `.yaml` picks the pane kind). New creates a playbook; Import
  takes a `.md`, `.yaml` or `.yml` path. Both select the new `.md`. Intro text describes playbooks.
- Store `adeWorkflowsUi`: drop `workflowMode` and the watch that forces YAML mode for a broken file
  (text is the only mode left). Still one concern: Workflows page UI.
- TanStack Query (`frontend/src/ade/v2/queries.ts`): `playbookTextKey`, `usePlaybookText(fileName)`,
  `useSavePlaybook` (scope `workflowSaveScope`), `useNewPlaybook`, `useImportPlaybook`; drop
  `useImportWorkflow`, `useNewWorkflow`, `useSaveWorkflow`. `frontend/src/ade/queries.ts:56` also
  invalidates `playbookTextKey` on the workflows push.

Avoided: a rich markdown editor or preview pane, a phase outline sidebar, a form over phases, a
second editor component.

### Old engine while playbooks coexist (until P889)

- Engine, `create_task`, `SetTaskWorkflow`, the task panel workflow switcher and the board read only
  `.yaml` through `Reader.Get/List` (`WorkflowsResult.Workflows`). `.md` files are invisible to them.
- A playbook reaches a task only through B's `workflow.pick`, recorded verbatim. Kira never resolves
  it here (P887 Part 2).
- YAML workflows stay listed, editable as YAML, convertible. Snapshots, statuses slots, library
  steps, Steps tab Form and YAML, Statuses tab unchanged.

### Removed now vs left for P889

Removed now (reachable only through the graph editor or the replaced import/new):

- Frontend: `AdeWorkflowGraph.vue`, `AdeStepNode.vue`, `AdeEndNode.vue`, `AdeResultEdge.vue`,
  `useStepRemoval.ts`, `board/workflowLayout.ts`, `stepScope.ts`; graph-only exports of
  `board/workflowGraph.ts` (`NODE_W`, `NODE_H`, `RANK_SEP`, `END_NODE_ID`, `stepNodeId`,
  `resultHandleId`, `GraphNode`, `Point`, `GraphEdge`, `Graph`, `routeIndex`, `aggregateEdges`, and
  every mutation only the removed draft actions call: expect `addStep`, `insertStep`, `moveStep`,
  `removeStep`, `setStart`, `clearRoute`, `normalizeOrder`, `clearStaleImplementers`; knip decides);
  draft actions listed in Findings; `AdeStepInspector` `library` prop and every `workflow`-scope
  branch (inspector and `inspector/*`); `adeWorkflowsUi.workflowMode`; `useSaveWorkflow`,
  `useImportWorkflow`, `useNewWorkflow`; `@vue-flow/core`, `@dagrejs/dagre` (root `package.json`,
  `bun.lock`); `copyCoverage.ts` `[id^="vue-flow__"]` selector part and its comment; en.json keys
  below.
- Go: `Reader.Import`, `Reader.New`, `TaskBoard.ImportWorkflow`, `TaskBoard.NewWorkflow`,
  `AdeTaskService.ImportWorkflow`, `AdeTaskService.NewWorkflow`, `ImportWorkflowArgs` (renamed
  `ImportPlaybookArgs`), `NewWorkflowArgs` (renamed `NewPlaybookArgs`).

Left for P889 (engine-side, row P889 names them): `SaveWorkflow` structured backend and
`Reader.SaveRenaming` (engine flow-test fixture writer; no UI caller after this part), YAML workflow
loading, `resolveWorkflowRef`, step library and Steps tab, step inspector in library scope, draft store
remainder and surviving `workflowGraph.ts` helpers (file keeps its name; P889 deletes it), statuses
slots, readable-names migration.

## Reuse search

Per feature and helper: `docs/architecture/primitives.md` read; `codegraph_explore` run with
`projectPath` of this worktree (queries: `adeflow Reader workflows configfs.Folder ImportWorkflow
SaveWorkflow`, `Reader.Import writer.go saveYamlFile createFile NewWorkflow resolveWorkflowRef`,
`proof markdown.go goldmark; Folder.List Folder.Save Folder.Watch WriteDocs TableProjection`,
`SaveRenaming RenameWorkflowID keepStem TaskBoard.Start workflowsFileChanged OnWorkflows`; index is
the main checkout's, files read directly where it missed); `scripts/dedup/families.ts` checked.

| Need | Hit | Use |
|---|---|---|
| Playbook folder: list, read, hash, atomic save with baseHash, watch | `configfs.Folder[T]` (primitive "Config folder store"); `Folder.Save`, `Read`, `Watch`, `WriteDocs` | reuse: second `Folder` instance on the same dir |
| Last-valid projection | `TableProjection` folder `workflows` | declined: shared folder key makes the YAML `List` forget `.md` rows; playbooks are never invalid. `adeflow.memProjection` reused |
| Workflow folder owner, watch wiring, docs, channel | `adeflow.Reader`, `TaskBoard.Start`, `scheduleWorkflows`, `adeTaskWorkflows` channel | extend: `Reader.Playbooks()`, `Reader.Watch` covers both, `Reader.List` fills `Playbooks`, `WriteDocs` section |
| Import from a path | `Reader.Import` | extend: becomes `Playbooks.Import`, same preamble, conversion added; old body deleted |
| New file with free stem | `Reader.New`, `slug`, `freeStem` (`writer.go:209`, `rename.go:46`) | reuse `slug`, `freeStem`; `Reader.New` deleted |
| Config edit / YAML edit | `config-edit` `Folder.Edit`, `yaml-edit` | no fit: playbook saves are whole-text user saves, no read-modify-write |
| Markdown parse | goldmark v2 (`internal/proof/markdown.go`) | reuse library; `proof`'s checker is a validator for a different payload, not shared |
| Text editor pane | `AdeYamlPane.vue` (CodeTextEditor, `useGuardedDraft`, SaveBar, SaveConflictAlert) | extend: generalize to `AdeFilePane.vue` with kind table; no second pane |
| Monaco keys | `monaco-edit-keys` (`attachModelEditKeys` via `useMonacoTextEditor`) | reuse through `CodeTextEditor`; nothing new |
| Broken-file notice | `ConfigFileProblem.vue` | reuse |
| Server state | TanStack Query `queries.ts` workflow keys and `workflowSaveScope` | extend with playbook keys |
| Clipboard | `useCopy` (`@workbench/behaviour/clipboard`, family `clipboard`) | reuse |
| Shared sync of config files | `configsync.syncableFile` | extend: `.md` in `workflows` |
| Guard families | `families.ts`: `yaml-edit`, `config-edit`, `file-watch`, `monaco-edit-keys`, `clipboard`, `debounce` | none newly matched; no new family: no repeated pattern is added |

No new shared seam, so no `primitives.md` row and no `families.ts` entry: the playbook store is a
`Folder` instance inside the workflows owner; `AdeFilePane` is page-local.

## Wire and bridge

`internal/bridge/adewire/wire.go` and `frontend/src/ade/v2/wire.ts` (additive except renames of
C-only types):

```go
type Playbook struct {
	ID     string   `json:"id"`
	Name   string   `json:"name"`
	Phases []string `json:"phases"`
}
type PlaybookEntry struct {
	FileName string         `json:"fileName"`
	Path     string         `json:"path"`
	Hash     string         `json:"hash"`
	Playbook *Playbook      `json:"playbook"`
	Error    *WorkflowError `json:"error"`
}
type PlaybookText struct { FileName, Path, Text, Hash string } // json fileName, path, text, hash
type SavePlaybookArgs struct { FileName, Text, BaseHash string } // json fileName, text, baseHash
type NewPlaybookArgs struct { Name string }   // was NewWorkflowArgs
type ImportPlaybookArgs struct { Path string } // was ImportWorkflowArgs
// WorkflowsResult gains: Playbooks []PlaybookEntry `json:"playbooks"`
```

`AdeTaskService` (`internal/bridge/adetask.go`): `PlaybookText(FileNameArgs)`, `SavePlaybook`,
`NewPlaybook`, `ImportPlaybook`; validation reuses `validateAdeBranchName` (file name, as the workflow
methods do), `validateAdeYaml` (size cap), `validateAdeName`, `validateAdePath`. Errors through
`adeTaskError` via `wfErr`. `TaskBoard` methods in `internal/ade/workflows.go`, each ending with
`scheduleWorkflows()`. Bound methods: regenerate `frontend/bindings`; `frontend/src/bridge/index.ts`
adds `adeTaskPlaybookText`, `adeTaskSavePlaybook`, `adeTaskNewPlaybook`, `adeTaskImportPlaybook`,
drops `adeTaskNewWorkflow`, `adeTaskImportWorkflow`. Mobile routes unchanged.

## Shared-file hunks

| File | C edit |
|---|---|
| `/packages/theme/src/i18n/en.json` | add `space.ade.workflows.playbooks.*`; change `page.intro.body`, `page.new.label`, `page.import.label`, `page.importPath.*`, `editor.copyYaml.label` (to `editor.copy.label`); remove `space.ade.workflows.graph.*`, `editor.mode.aria`, `common.graph.label` if no other reader, workflow-scope inspector keys knip/catalog report unused |
| `internal/bridge/adewire/wire.go`, `frontend/src/ade/v2/wire.ts` | types above; `WorkflowsResult.playbooks` |
| `frontend/src/bridge/index.ts`, `internal/bridge/adetask.go` | 4 methods added, 2 removed |
| `internal/mobileweb/routes.go` | none |
| `tests/contract/` | new `ade-playbooks.json`; `ade-workflow-editor.json`, `ade-readable-names.json` regenerated |
| `docs/architecture/ade.md`, `known-open-items.md` | Workflows section and graph lines only |
| `tests/ui/ade-v2-workflows.spec.ts` | C rewrites graph tests out; A's prompt preview hunk merges onto what stays (see Risks) |
| `frontend/src/ade/queries.ts` | one invalidation line |
| `tests/ui/support/mockRuntime.ts`, `ipcChannels.ts`, `adeV2.ts` | playbook methods and `playbooks: []` default; drop graph helpers |

Spec files outside the batch table that drive the graph inspector (`ade-ids`, `ade-readable-names`,
`ade-v2-automations`, `ade-v2-flat-steps`, `ade-v2-return-limit`, `ade-v2-sandbox`,
`ade-v2-stage-settings`, `ade-v2-task-status`, `agent-provider`, `consistency`, `copy-coverage`,
`ui-leftovers`, visual `ade-review-step`, `screenshots/build/startTask.shot.ts`) are owned by neither A
nor B; C edits them. Rule per test: a field that the library-scope Form still edits is retargeted to
the Steps tab; a workflow-scope-only assertion (step position, library link, Reset, Detach, Save to
library, skip, implementer, step-id routes, graph edges and layout) is deleted, its backend behaviour
staying covered by flow tests.

## Tests

Flow, new `internal/flows/adeflow/playbooks_test.go`, contract scenario `ade-playbooks` (writes with
`app.Contract`):

1. `TestPlaybookImportConvertsWorkflow`: `SaveWorkflowYaml` a workflow with an agent step with
   `prompt_extra`, a library reference, a script step whose command holds a triple backtick, a review
   step, a manual step with session, a `skip: true` step, a `status:` and ok results with
   descriptions; `ImportPlaybook{path: entry.path}`. Keys `ImportPlaybook#converted`,
   `PlaybookText#converted` (exact markdown), `ImportPlaybook#exists` (second call, error text).
2. `TestPlaybookImportMarkdown`: external `.md` with no `#` title, a fenced block holding `## not a
   phase`, `###` hints. Keys `ImportPlaybook#markdown` (name = stem, phases exclude the fence),
   `ImportPlaybook#badext` (error), `ImportPlaybook#badyaml` (error with line).
3. `TestPlaybookNewEditConflict`: `NewPlaybook{name: "Release check"}` twice (second gets `-2`); keys
   `NewPlaybook`, `PlaybookText#new`, `SavePlaybook#edited` (title and phases follow the text, stem
   unchanged), `SavePlaybook#conflict` (stale baseHash, error text).
4. `TestPlaybookListAndWatch`: folder with a `.yaml`, a `.md`, a same-stem pair, `AGENTS.md`,
   `README.md`, a non-UTF-8 `.md`; external write of a new `.md` fires the workflows channel. Key
   `Workflows#playbooks`.

Converted fixtures (removed methods): `flows/adeflow/workflows_test.go` (16, 43, 50: import and new
become playbook calls or `SaveWorkflowYaml`), `flows/adeflow/readablenames_test.go` (133, 176: create
with `SaveWorkflowYaml`), `internal/ade/workflows_test.go:63`, `internal/adeflow/writer_test.go:313`
(`Reader.New` test deleted with the function; the import test there moves to `Playbooks`). Drop
`app.Contract` writes whose only reader was a deleted graph UI test; keep their assertions.

UI spec, new `tests/ui/ade-v2-workflow-playbooks.spec.ts`, mock answers from `ade-playbooks.json`:

- list shows the Playbooks section with phase titles and the old engine section; `README.md` absent;
- selecting a playbook opens the markdown editor with `PlaybookText#new`; typing then Cmd+S sends
  `SavePlaybook` with the text and the list shows `SavePlaybook#edited`'s name;
- `SavePlaybook#conflict` shows Reload and Overwrite;
- Convert on a YAML entry sends `ImportPlaybook` with the entry path and selects the `.md`, editor shows
  `PlaybookText#converted`; Convert is off when the `.md` exists;
- Import path sends `ImportPlaybook`; `#badext` shows its error;
- Select All, Undo, Redo inside the markdown editor (retarget of the existing YAML edit-keys test,
  which stays for YAML).

Unit tests: none new. The parse is goldmark plus two heading levels; the converter is covered
byte-exact by the contract. Deleted with their subject: `ade-v2-workflow-layout.spec.ts`,
`tests/visual/ade-workflow-graph.spec.ts` and its `-snapshots` dir, graph tests in
`ade-v2-workflows.spec.ts`.

Runs: Go build, vet, `go test ./apps/kira-space/internal/adeflow/... ./internal/configfs/...
./apps/kira-space/internal/configsync/... ./apps/kira-space/internal/ade/ -run Workflow`, flow
tests touched (`-run 'Playbook|Workflow|ReadableNames|StepLibrary'`) under
`flock /tmp/kira-v0336-heavy.lock`; typecheck, lint, `lint:dead`, `lint:dead:go`, `lint:rules`
(catalog, check-docs); Playwright: new spec plus every edited spec, under the lock. Visual and
screenshot changes run in PR CI.

## Dead code checks

- `bun run lint:dead` (knip): no unused file, export or dependency (`@vue-flow/core`, `@dagrejs/dagre`
  gone from `package.json` and `bun.lock`).
- `bun run lint:dead:go`: `Reader.Import`, `Reader.New` and the two `TaskBoard`/bridge pairs gone; no
  new unreachable function; baseline only down.
- Manual sweep knip cannot see: Pinia store members (`adeWorkflowDraft` returns only used actions;
  `grep -rn "draft\.<action>"` for each), `useStepScope` gone with every `!library` branch,
  `rg -n "vue-flow|dagre|workflowMode|ade-wf-graph|ade-wf-node|ade-wf-mode" apps packages site`
  returns nothing outside history docs.
- Catalog: `lint:rules` unused-key and missing-key checks pass; no orphan en.json key.

## Docs

- `docs/architecture/ade.md` Workflows: new bullets for playbooks (format conventions, storage and the
  two-folder rule, import and conversion, New template, editor, coexistence with YAML, never applied by
  Kira). Remove graph bullets (P247 graph editor, `workflowGraph.ts` model, `setRoute`, Move up/down,
  manual implicit edge, editor mode, P255 layout lock, graph add menu, workflow step inspector
  library link line). Keep the kind-change confirm bullet (library Form). Readable-names bullet:
  structured save has no UI caller.
- `docs/architecture/known-open-items.md`: delete the graph visual baseline item (349); drop "1 ADE
  workflow graph" from 350's count.
- Folder `AGENTS.md`: generated from `PlaybookDocModel()`.
- `site/src/data/shots.ts` `build-start-workflow`: title, alt, caption for the playbook editor.

## Steps and commits

Worktree setup per batch plan (`v0336-c`). Commit by path, never `-A`.

1. `feat: playbook store, import and conversion` — `internal/adeflow/playbook.go` (`Playbooks`,
   `decodePlaybook`, `List`, `Read`, `Save`, `New`, `Import`, `WorkflowToPlaybook`,
   `PlaybookDocModel`), `reader.go` (`Playbooks()`, `Watch`, `List`, `WriteDocs`), `writer.go`
   (delete `Import`, `New`), `writer_test.go`, `internal/configsync/modules.go`.
2. `feat: playbook bridge methods` — `wire.go`, `internal/ade/workflows.go` (4 added, 2 removed),
   `internal/ade/workflows_test.go`, `internal/bridge/adetask.go`, converted flow fixtures, new
   `playbooks_test.go`, `tests/contract/ade-playbooks.json` (`KIRA_CONTRACT=write`), regenerated
   bindings (not committed).
3. `feat: markdown playbook editor on the Workflows page` — `wire.ts`, `bridge/index.ts`,
   `queries.ts`, `ade/queries.ts`, `AdeFilePane.vue` (renamed), `AdeWorkflowEditor.vue`,
   `AdeWorkflowsTab.vue`, `AdeLibraryStepEditor.vue` (pane rename), `adeWorkflowsUi.ts`, en.json adds
   and changes.
4. `refactor!: remove the workflow graph editor` — deletions and narrowing listed above, package
   removals, `copyCoverage.ts`, en.json removals, flow `app.Contract` drops, regenerated contracts.
5. `test: playbook UI spec; retarget graph inspector specs` — new spec, mock runtime and support
   helpers, edited specs, deleted layout and visual specs, `startTask.shot.ts`, `shots.ts`.
6. `docs: playbooks in ade.md` — `ade.md`, `known-open-items.md`.

Then the batch landing steps (rebase, regenerate contracts and bindings, rerun own specs, ff-merge).

## Risks

- `ade-v2-workflows.spec.ts` conflict with A (prompt preview literals). If A's hunk sits in a graph
  inspector test C deleted, keep the deletion and move A's expectation to the library-scope Form test
  when the preview is shown there; otherwise take A's hunk.
- Any non-`AGENTS.md` markdown file in the workflows folder becomes a playbook. Documented in
  `AGENTS.md`; pattern filter drops names Save could not write.
- Site shot: `build-start-workflow` needs a playbook in the shot seed. If it fails in Pages, P883's
  fallback hides it; the shot runs in PR CI first.
- B's `status.set` argument form is not in the batch contract. Imported `Status:` lines carry the
  status id; B's planner is told it should accept id or name.
- Removing `workflowMode` changes the open-broken-file path: a broken YAML already shows in the YAML
  pane, so no state is lost.

## Owner-pending defaults

1. Structured `SaveWorkflow` backend stays until P889 as the engine-test fixture writer (no UI caller).
   Alternative: remove now and convert 20 fixture call sites in 9 files.
2. Existing YAML workflows convert on demand (Convert button, Import path). No start-up migration;
   P889 runs `WorkflowToPlaybook` over leftovers when YAML loading goes.
3. Imported status hint is the stored status id; the convention accepts a name or an id.
4. A playbook's stem never follows title edits.
5. Playbooks and old-engine workflows share one tab, playbooks first, until P889 deletes the second
   section.
