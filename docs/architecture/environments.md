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

- A consumer reads one environment: `off` (default when absent), `active` or a pinned environment stem. `Binding.EnvironmentID(active)`; a pinned stem maps to its row through `Service.Resolve` (unknown stem is `NotFound`). Collections store it as `environment` in the collection file; a scratch request (no collection) reads the active one. Part 2 adds scratch tabs and other consumers.
- Precedence lives in Go only: `Effective(layers...)`, environment layer first, then collection. First row of a name wins inside a layer; a higher layer's secret shadows lower layers even when unset or unreadable. `Service.EffectiveFor(collection, active)` applies the binding; `NewResolver(collection, active)` resolves secrets for a send. The renderer substitutes plain values from `EnvironmentsService.Effective` and `variablesForSend` follows the binding; Go resolves secret references.

## Bound surface and events

- `EnvironmentsService`: `List`, `Create`, `Delete`, `Duplicate` (copies sealed values), `Reorder`, `SetActive`, `AgentAccess`, `Effective`. `VariablesService`: `List`, `History`, `Reveal`, `RevealHistory` (either owner). `VariablesEditService`: `Edit`, `Unlock` (one batch across collection and environment files). `ApiConfigService` keeps the combined view, owner-tagged secrets and file calls routed by suffix.
- Event `kira:environments:changed` (`ApiDataChanged` payload; kinds `environments`, `variables` scope environment, `config`). Collection changes stay on `kira:api:dataChanged`.

## Config sync

- Module `environments`, shared mode, same literal-credential gate as `api`. A shared `api/*.environment.yaml` shows as a blocked row (move it to `environments/`) and never applies.

## Migration from v0.3.32 (drop at v0.4.0)

- SQL `0128_p862_environments.sql`: copies `api_environments`, the environment rows of `api_variables` and their history into the new tables with the same ids, rebuilds `api_variables` without `environment_id` and `secret_value`, renames the `config_last_valid` folder.
- `environments.MoveFromAPI` (appwire startup, idempotent): copies each `*.environment.yaml` from the api folder, copies referenced sealed secrets owner `api` to `environments`, adds `environment: active` to collection files without the key (keeps the old active-environment behavior), moves the config sync mode, deactivated list and merge bases, then removes the originals and the moved secrets no collection file names. Marked `// drop at v0.4.0` (`migrate.go`).

## Tests

- Unit `environments/effective_test.go` (layer, shadowing and duplicate-name matrix).
- Flows `envflow`: `TestEnvironmentsResolve` (contract `environments-resolve.json`), `TestEnvironmentsMigration`; `configsyncflow` `TestEnvironmentsModuleAndMovedFile`; storage `TestMigration0128Environments`. The `apiflow` flows cover variables, edits, agent access and files over both stores.
