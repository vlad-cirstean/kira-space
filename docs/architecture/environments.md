# Environments (P862)

Global environments, independent of the Api module. Package `apps/kira-space/internal/environments`.

## Files and storage

- Folder `~/.kira-space/config/environments` (config folder `environments`). One `<id>.environment.yaml` per environment: `name`, `description`, `color`, `variables`, agent keys (`agent`, `agentHosts`, `agentAutoApproveReads`, `agentReview`). File stem is the id. `AGENTS.md` beside them is generated (`environments_intro.md` plus schema rule docs). Cap 1 MiB per file.
- `environments.Store` owns the folder and every write to `environments`, `environment_variables`, `environment_variable_history`: files are the source of truth, tables are projections. `is_active` and `sort_order` are app state (`SetActive`, `Reorder`; no file write). Invalid file: last good rows keep serving (`config_last_valid` folder `environments`), a problem with line is published.
- Variable rows and history of both owners share code (`SyncVariables`, `VariableTable`), as do the two stores' edit plans (`PlanVariableEdits`, `CommitPlans`: validate every file in both stores before the first write).

## Secrets

- Sealed in `secret_values` scope `variable`, owner `environments` for environments and `api` for collections. AAD is the scope only, so a move between owners copies sealed bytes without opening them. `Secrets` wraps one owner; `layeredSource` routes a reference by namespace.
- Reveal and unlock go through the shared `localauth.Authorizer`, same grace window as connections.

## Binding and precedence

- A consumer reads one environment: `off` (default when absent), `active` or a pinned environment stem. `Binding.EnvironmentID(active)`; a pinned stem maps to its row through `Service.Resolve` (unknown stem is `NotFound`). Collections store it as `environment` in the collection file, and `CreateCollection` writes no key, so a new collection reads none; `CollectionsService.SetEnvironment(collectionId, binding)` edits it (a pinned binding is the file stem). A scratch request tab (no collection) keeps its binding in `tab.state.environment`, defaulting to `off` (`active` for a tab saved before P862, drop at v0.4.0). An imported collection is written bound to `active`.
- Precedence lives in Go only: `Effective(layers...)`, environment layer first, then collection. First row of a name wins inside a layer; a higher layer's secret shadows lower layers even when unset or unreadable. `Service.EffectiveFor(collection, active)` applies the binding; `NewResolver(collection, active)` resolves secrets for a send. The renderer substitutes plain values from `EnvironmentsService.Effective` (`effectiveForSend(tabId, itemId)` in `studio/api/state/effectiveForSend.ts`: a collection send passes the caller's active environment and Go applies the binding, a scratch send passes the environment its binding names); Go resolves secret references. A pinned stem naming no environment resolves to none.

## Bound surface and events

- `EnvironmentsService`: `List`, `Create`, `Delete`, `Duplicate` (copies sealed values), `Reorder`, `SetActive`, `AgentAccess`, `Effective`. `VariablesService`: `List`, `History`, `Reveal`, `RevealHistory` (either owner). `VariablesEditService`: `Edit`, `Unlock` (one batch across collection and environment files). `ApiConfigService` keeps the combined view, owner-tagged secrets and file calls routed by suffix.
- Event `kira:environments:changed` (`ApiDataChanged` payload; kinds `environments`, `variables` scope environment, `config`). Collection changes stay on `kira:api:dataChanged`.

## Frontend

- Code lives in `packages/workbench/src/environments/`; the app provides an `EnvironmentsSeam` at startup (`apps/kira-space/frontend/src/environments/seam.ts`, via `startStudioSync`), because a package cannot import app code. Server state is TanStack Query (`queries.ts`: list, variable rows per owner, `Effective`, config files); `applyDataChange` turns each `kira:api:dataChanged` and `kira:environments:changed` change into a refetch.
- One Pinia store `useEnvironmentsStore`: the environment list, the active selection and each incognito tab's in-memory pick (an incognito tab on the `active` binding picks for itself, never moving the app-wide one). `resolveEnvironmentId(list, binding, override)` is the one binding lookup.
- One picker `EnvironmentPicker.vue`: mode `active` (status bar `EnvironmentStatusItem.vue`, every module) and mode `binding` (request toolbars: Off, Active (name), each environment pinned). A saved request edits its collection's binding; a scratch tab edits its own state.
- One editor tab, kind `environments-editor` (`EnvironmentsView.vue`: the matrix, the file editor, config problems), global like a terminal: it opens in the visible workspace, one per workspace, from the picker, the collections panel or the shortcut `app.environments` (⌥⌘E, in every module). Persisted `environments` and `variable-set` tabs reopen as it (`restoreLegacyVariableTabs`; drop at v0.4.0).

## Runs and ADE script references (P862 Part 3)

- A run file carries `environment` (`off`, `active` or an environment stem; `scripts.BindingRE`, key omitted when `off`). Form node edit `environment` (`unsetWhen: off`); `RunScriptTab.vue` shows the binding picker (mode `binding`).
- Seam `scripts.EnvSource` (`func(binding, shell) (RunEnv, error)`), implemented by `environments.Service.RunEnv` and wired in appwire into `scriptruns.Service.Environment` and `ade.TaskBoardDeps.Environment`. Shell scripts get every exportable variable (name `^[A-Za-z_][A-Za-z0-9_]*$`, no `KIRA_` prefix), secrets included; smart scripts get plain values only. Anything left out is in `RunEnv.Skipped`; `HasSecret` is true when the environment holds a secret. Secrets open in Go only.
- Order: environment variables first, then params and built-ins, so `KIRA_*` always wins. A secret value joins the masker (`secrets.Masker`) and never appears in command text; the preview shows it by name, masked. Preview rows use `FromVar` `env:<name>`; `Preview.EnvSkipped` and `Preview.EnvSecret` feed the skipped line. A pinned stem naming no environment is the preview blocker "environment <id> no longer exists."
- `scriptruns.Begin` without a launch token (a script with no params starts a terminal directly) plans the run itself when the script is bound, so its environment reaches the process.
- MCP `run_script` of a script whose environment holds a secret always asks approval (`ScriptPlan.EnvSecret`), even with `mcp.run: allow`.
- ADE `resolveScriptRef` (prepare_run, deployed_sha_run, smart steps) inherits the referenced script's own `environment` through the same seam (`ade/scriptref.go`, `referenceEnv`).
- Tests: flows `envflow.TestRunsEnvironment` (contract `runs-environment.json`, read by `tests/ui/automations-environment.spec.ts`), `dbmcpflow.TestDbMcpScriptEnvironmentApproval`, `adeflow.TestRepoScriptPrepareRunEnvironment`; unit `environments.TestExportable`.

## Config sync

- Module `environments`, shared mode, same literal-credential gate as `api`. A shared `api/*.environment.yaml` shows as a blocked row (move it to `environments/`) and never applies.

## Migration from v0.3.32 (drop at v0.4.0)

- SQL `0128_p862_environments.sql`: copies `api_environments`, the environment rows of `api_variables` and their history into the new tables with the same ids, rebuilds `api_variables` without `environment_id` and `secret_value`, renames the `config_last_valid` folder.
- `environments.MoveFromAPI` (appwire startup, idempotent): copies each `*.environment.yaml` from the api folder, copies referenced sealed secrets owner `api` to `environments`, adds `environment: active` to collection files without the key (keeps the old active-environment behavior; a collection created afterwards has no key and reads none), moves the config sync mode, deactivated list and merge bases, then removes the originals and the moved secrets no collection file names. Marked `// drop at v0.4.0` (`migrate.go`).

## Tests

- Unit `environments/effective_test.go` (layer, shadowing and duplicate-name matrix).
- Flows `envflow`: `TestEnvironmentsResolve` (contract `environments-resolve.json`, read by `tests/ui/studio/environments-resolve.spec.ts`, which asserts the same resolved URLs, masked header and picker labels), `TestEnvironmentsMigration`; `configsyncflow` `TestEnvironmentsModuleAndMovedFile`; storage `TestMigration0128Environments`. The `apiflow` flows cover variables, edits, agent access and files over both stores.
