# P962 review: stream F early work (Docker and automation rows)

Base `b39f3793`, tip `a12dc541`. Tier normal, read in full. All findings state: open.
Paths are under `apps/kira-space-gpui/crates/` unless they start with `packages/`, `apps/` or `scripts/`.

Counts: critical 0, important 1, minor 2.

Method: each function read against its web source (`packages/docker-ui/src`, `packages/workbench/src/automations`) and its Go
wire type; formatters read against `packages/theme/src/format.ts`. Reuse: `primitives.md`, `families.ts`, `codegraph_explore`. Nothing
compiled or run. No behaviour difference from the web found: filters, order, tie breaks, group counts, empty texts, badge
variants, report lines all match. No security or performance finding.

## Important

- **F-1** `kira-ops/src/automations/runs.rs:16-72,91`. Run rules sit in a slice, but other slices need them. `upsert_run`,
  `is_live`, `state_label`, `state_variant`, `elapsed_text`, `run_report` have web users outside automations:
  `AdeAutomationsBlock.vue`, `AdeAutomationChip.vue` (streams E, G), `OperationsPanel.vue` through `useAutomationOps.ts` and
  `runningOps.ts` (O4, `kira-shell`), `TerminalTabView.vue`. `scripts/checks/crates.ts:61` refuses slice on slice. So E and O
  either copy these or move them later. A second state table already exists: `kira-core/src/tabs/kinds.rs:40,263` (`RunState`,
  run tab badge), while this file matches raw strings. Fix: move run rules to a core crate through an owner request, before E or O4
  starts, with a `primitives.md` row; feed the tab hook from the same state parse. Docker rows and `panel.rs` stay in `kira-ops`.

## Minor

- **F-2** `kira-ops/src/lib.rs:28`. `matches_query` is the web's shared `behaviour/match.ts` helper, private to one slice. Same
  trim, lower-case, contains rule is already written by hand in `kira-core/src/oplog.rs:38`,
  `kira-core/src/behaviour/log_filter.rs:54` and `kira-git/src/refs_popover.rs:189`. No Rust owner exists, so other
  slices will add more copies. Fix: request one function in `kira-core` or `kira-ui` with a `primitives.md` row; use it here.
- **F-3** `kira-ops/src/docker/containers.rs:159`. `port_label` hides the port list. Web splits `publishedPorts`
  (`packages/docker-ui/src/lib/format.ts:31`) from the row's label, since `ContainerTable.vue:173` and `ContainerDetail.vue:178` show
  every port. F1 table and detail cannot use `port_label` and would repeat the dedup and sort. Fix: public `published_ports`, label on top.

## Unused rows

No view calls any of these functions yet, and `pub` hides that from the compiler. Each one has a web counterpart that F1, F3 or
F4 ports, so none is speculative. Not a finding. Check at the F1, F3 and F4 packets that each export has a caller; delete the rest.
