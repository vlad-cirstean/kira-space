# v0.3.33 code review round 2

Base `061c41790`, HEAD `f82ac246c` (`git diff 061c41790..HEAD`, round 1 fixer commits
`c62359c51..f82ac246c` included). Reviewer reports only; one Sonnet fixer follows.

Counts: 0 blocker, 3 major, 3 minor, 0 nit.

## Findings

### R2-01 (major, security) Insert of a prepared script can run commands without Enter

- `packages/workbench/src/terminal/terminalRenderer.ts` `pasteIntoTerminal` (`attached.term.paste(...)`),
  source `apps/kira-space/internal/dbmcp/prepare_tool.go:49-54` (script kind checks only UTF-8 and NUL).
- Scenario: agent (or prompt injection reaching it) calls `prepare` with kind `script` and text
  `echo hi\x1b[201~\nrm -rf ~/x\n`. User clicks Insert. `@xterm/xterm` 6.0.0 `paste()` only maps
  `\n` to `\r` and wraps in `\x1b[200~ … \x1b[201~` (`src/browser/Clipboard.ts:13-26,52-54`); it
  does not strip ESC. Embedded `\x1b[201~` ends bracketed paste early, the following `\r` executes
  the rest at once. Breaks the bar's stated contract ("runs nothing until the user presses Enter").
  `CodeBlock` shows ESC invisibly, so the user cannot spot it.
- Fix: refuse C0 control characters other than `\t`, `\n`, `\r` in `prepare` text (all kinds), and
  defensively strip `\x1b` (or any C0 except `\t\n\r`) in `pasteIntoTerminal` before `term.paste`.

### R2-02 (major) Window-close Discard keeps drafts of file tabs that are not mounted

- `apps/kira-space/frontend/src/views/repo/useFileEdit.ts:348-354` (discardGen watch, line 350),
  `apps/kira-space/frontend/src/views/repo/useUnsavedClose.ts:29`, `internal/shell/closeflush.go:152`.
- Round 1 fix only reaches mounted editors: the watch lives in `useFileEdit`, which runs per mounted
  view. A tab switched away keeps its `useFileEditStore` session (dirty) and its Monaco model in the
  `monaco.ts` model cache; `RepoFileView.resolveText` restores the draft from that model on remount.
- Scenario: edit file A, switch to tab B, close last window, Discard. Window hides; Go `Drop(key)`
  zeroes the count. Tab A's session stays dirty, `dirtyCount` does not change, so no new
  `lifecycleSetUnsaved` is sent. Reopen from Dock: draft A is still there, and the next window close
  or quit no longer prompts (Go count 0), so that draft is later lost silently.
- Fix: make `discardDrafts` act on the store, not mounted views: for every dirty session, end it and
  drop the cached model (`disposeModel` for its uri / `dropRepoFileTab`), so a remount reads disk; keep
  the mounted-view reload only to refresh visible buffers. Also covers a `reload()` that fails
  (`readFresh` error, `tooLarge`), which today leaves the session dirty with Go count dropped.

### R2-03 (major) Incognito tab environment override is not reactive

- `packages/workbench/src/environments/store.ts:79` (`const overrides = new Map<string, string>()`),
  read by `overrideFor`, `environmentIdFor`, `environmentFor`, `colorFor`.
- `overrides` is a plain `Map` in the store closure. Every computed reading it caches the old value:
  `EnvironmentPicker.vue` `shown`/`label`/`value`, `useRequestChrome.ts:27` `envColor`,
  `effectiveForSend.ts:101-109` `environmentId`/`sendId` (feeds `useEffective`).
- Scenario: incognito request tab on the active binding, pick environment B in the picker. The
  trigger label, radio mark, head colour and the variables panel keep showing the app-wide
  environment; `effectiveForSend` (non-computed) sends with B. Display and send disagree. Moved from
  the old `incognitoEnvByTab` Map unchanged, no spec covers it.
- Fix: `reactive(new Map())` (or a `ref<Record<string,string>>`) for `overrides`.

### R2-04 (minor) `<<` in arithmetic is parsed as a heredoc, breaking later single-quoted placeholders

- `apps/kira-space/internal/ade/vars.go:105-110` (`bareSpecial` `<<` case), `parseHeredoc` `:142`.
- Regression from round 1 fix `c62359c51`. Any bare `<<` starts a pending heredoc, including
  arithmetic shift. Confirmed with a throwaway test (bash):
  `echo $((1<<2))\necho '{task}'` rewrites to `echo '${KIRA_VAR_TASK}'` and prints the literal
  `${KIRA_VAR_TASK}`; same for `(( x <<= 1 ))`. Every line after is copied as "heredoc body" with no
  quote tracking until a line equal to the bogus delimiter (`2`, `=`). Values still never execute
  (env refs only), so impact is wrong output, not injection.
- Fix: do not treat `<<` as a heredoc inside `$((`/`((` arithmetic (track paren depth after `$((`
  / leading `((`), or require the word after `<<`/`<<-` to start with a letter, `_`, or a quote.

### R2-05 (minor) Postman collection import can still bind to an existing saved secret

- `apps/kira-space/internal/apifiles/import.go:87` (`environments.ImportVariables(stem, tree.Variables, nil, nil)`).
- Round 1 seeded `taken` for environment imports only. Collection deletes never remove secrets
  (no `Secrets.Delete` in `apifiles` besides the user's `DeleteSecret`), and the Unused secrets list
  exists for exactly those leftovers. Scenario: collection `foo` with secret `token` saved, delete the
  collection, import a Postman collection named `foo` with secret variable `token`. New file
  references `${secret:foo.token}`, the old saved value resolves, and sends carry it while the user
  expects an unset secret.
- Fix: seed `taken` from `s.secretNames()` (saved plus referenced, `apifiles` namespace) in
  `importCollectionLocked`, as `environments.importLocked` does.

### R2-06 (minor) Incognito "Off" pick is wiped by the next environment list change

- `packages/workbench/src/environments/EnvironmentPicker.vue:55-66` (`choose`), `store.ts:96-102`.
- In-memory mode stores `BINDING_OFF` (`'off'`) as the override id. The eviction watch drops every
  override with `id !== '' && !ids.has(id)`; `'off'` is never a row id, so any real list change
  (create, rename, setActive from another window) silently reverts the incognito tab to the
  app-wide active environment, and its sends then carry that environment's values.
- Fix: map an in-memory Off pick to `''` (the store's documented "none"), so the watch keeps it.

## Coverage

Read on disk:

- Round 1 fix commits `c62359c51..0dde49a25`: `ade/vars.go` (heredoc/comment parser, probed with a
  throwaway bash test, deleted), `ade/statefile.go` diskRev, `environments/lifecycle.go`
  ImportVariables/importLocked taken seeding, `apifiles/import.go`, `filesearch/search.go` drain,
  `shell/closeflush.go` Drop, `state/fileEdit.ts`, `useFileEdit.ts`, `useUnsavedClose.ts`,
  `codeworkspace/edit.go` comment.
- Workbench environments components: `EnvironmentPicker.vue`, `EnvironmentStatusItem.vue`,
  `UnusedSecrets.vue`, `EnvironmentsView.vue`, `EnvironmentsMatrix.vue` (script and header),
  `AgentAccessForm.vue` (script), `ConfigProblems.vue`, `EnvironmentFileEditor.vue`,
  `EnvironmentColumnMenu.vue`, `fileEditor.ts`, `module.ts`, `store.ts`; moved-file diffs of
  `VariableCell.vue`, `VariableHistoryMenu.vue`, `matrixModel.ts`, `reveal.ts`; host seam
  `apps/kira-space/frontend/src/environments/seam.ts`, `studio/api/state/effectiveForSend.ts`.
- `apifiles` after the move: `variables_edit.go`, `store.go` additions (Binding, Bindings,
  SetBinding, secretNames, pruneOrphans), `changes.go`, `import.go`.
- New terminal prepared-script surface: `PreparedScriptBar.vue`, `terminalRenderer.ts` diff,
  `TerminalTabView.vue` diff, `dbmcp/prepare_tool.go`, xterm 6.0.0 paste path.
- `AdeFileViewer.vue` script (edit/unmount lifecycle).

Frontend rules checked in the files above: all `<script setup lang="ts">`, shadcn-vue primitives,
Tailwind classes, VueUse (`useElementSize`, `useFocus`, `useWindowFocus`), TanStack Query for bridge
state, one-concern Pinia stores. No violation found. CLI-credentials and fileservice rules: no new
violation found in the code read.

Not reached: `environments/edit.go`, `environments/store.go` (beyond secretNames), `migrate.go`,
`runenv.go`, `bridge/environments.go`, storage migration `0128`, `scriptruns` env binding and
scheduler, `scripts/envbind.go`, `menus.ts`, `variableSet.ts`, `queries.ts` (round 1 covered the
store and queries), `AgentAccessForm.vue` template, rest of `EnvironmentsMatrix.vue` template,
ADE v2 files tree (`fileTreeModel.ts`, `useTaskFiles.ts`, `AdeFileTree.vue`), the other ADE v2
frontend diffs, `llmprompts`, harness hook changes, i18n catalog. Performance: nothing real found
in the code read (filesearch drain is O(remaining outcomes), bounded by in-flight workers).
