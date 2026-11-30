# v0.3.27 review findings

Base commit: `fab871c5d` (v0.3.26 merge, #59). No review-findings or review-fix commit exists on
`chapter/v0.3.27` after it. Scope: `git diff fab871c5d..e61e63fce` (P762-P767: agent worktree
selector, task files main worktree, colour slots 0112, palette and status colours 0113, colour band
rollout, links redesign, Studio tree tint, fileservice commit fix). Docs, mockups and screenshots
checked only for placement: all sit under `docs/v0.3.27/` (removed at close) except one updated
visual baseline, which is correct.

Counts: 1 important, 5 nit.

## Important

### R1. Legacy identity names render as a hue the picker never shows checked

- Where: `packages/theme/src/colour.ts:32` (`LEGACY`), `internal/palette/palette.go:19-27`;
  pickers `apps/kira-space/frontend/src/repo/RepoIdentity.vue:40`,
  `apps/kira-space/frontend/src/repo/RepoList.vue:221-233` (colour submenu),
  `apps/kira-space/frontend/src/studio/project/connection/ConnectionGeneralTab.vue:151`,
  `apps/kira-space/frontend/src/studio/api/EnvironmentFields.vue:47`,
  `packages/workbench/src/automations/form/RunScriptTab.vue:78`.
- What: `cyan`, `olive`, `indigo` stay storable and paint as `sky`, `lime`, `blue` through
  `hueOfName`. No migration rewrites them, and every picker binds the raw stored value against
  `PALETTE_COLOR_CHOICES`, which no longer holds `cyan`. `cyan` was an offered choice before this
  chapter (base `PALETTE_COLOR_CHOICES`: none, red, amber, green, cyan, blue, magenta, grey) and the
  base `AutoRepoColor` rotation assigned it to every sixth imported repo (`autoRepoColors` ended in
  `"cyan"`). So this hits ordinary existing rows, not only rows with long-retired colours.
- Failure: a repo auto-coloured `cyan` under v0.3.26 shows a sky band on the Plan, repo list and
  chips. Its Colour field and the repo context menu's colour radio show no swatch checked. The user
  cannot tell which colour is set; the band and the picker disagree. Same for connections,
  environments and scripts saved with `cyan`.
- Second effect: CLAUDE.md "Minor bumps drop legacy code" requires the next minor to delete
  `LEGACY` and the legacy names in `palette.valid`. With no data migration, that deletion makes
  `scanConnectionRow` (`repos/connections.go:70`) drop every `cyan`/`olive`/`indigo` connection
  row and `coerceEnvironmentColor` (`repos/variables.go:34`) reset environments to `none`.
- Fix: migrate the stored names in this chapter. A `0114` migration rewrites `code_repos.color`,
  `api_environments.color`, `scripts.color` and `script_runs.color` (`cyan`->`sky`,
  `olive`->`lime`, `indigo`->`blue`). Connection and api/script config files normalize the name on
  load and write it back on next save (or the loaders map it before validation). Then the legacy
  names stay accepted for this minor only, as the rule intends. Short of that, bind every picker
  through a shared normalizer (`hueOfName`-style legacy map on the model value) so the checked
  swatch matches the painted band.

## Nit

### R2. Dead palette exports

- Where: `internal/palette/palette.go:42-43` (`StatusColors()`), `internal/palette/palette.go:10`
  (`TaskHues` exported mutable array), `packages/theme/src/colour.ts:28` (`PICKER_HUES`).
- What: `StatusColors()` has no Go caller; only `tests/unit/colour-palette.spec.ts` reads the
  source text. `PICKER_HUES` has no caller outside that spec. `TaskHues` is an exported `var`
  array any package can assign into (`palette.TaskHues[0] = ...`), changing slot order process-wide.
- Failure: none at runtime today; an unused API surface the unit guard pins, and a mutable global
  that the slot order depends on.
- Fix: drop `StatusColors()` and `PICKER_HUES` (point the spec at `statusColors`/
  `PALETTE_COLOR_CHOICES`), unexport `TaskHues` behind a `TaskHue(slot int) string` accessor.

### R3. Status colour set declared twice on the frontend

- Where: `apps/kira-space/frontend/src/ade/v2/wire.ts:747` (`StatusColor` union) and
  `packages/theme/src/colour.ts:146-157` (`STATUS_COLORS`, `StatusColour`).
- What: two hand-written lists of the same 9 names, plus the Go list. The class maps are keyed by
  `StatusColour`, the wire and props by `StatusColor`.
- Failure: a palette edit that updates one list and not the other compiles while a status chip
  indexes `STATUS_CHIP_CLASS` with a name it lacks (undefined class, unstyled chip).
- Fix: `export type StatusColor = StatusColour` in `wire.ts` (or import `StatusColour` at the
  call sites).

### R4. `ade_tasks.color` CHECK still allows slots 10-19

- Where: `apps/kira-space/internal/storage/testdata/schema.sql:256` (from
  `0093_p571_orchestrator.sql:11`); `0112_p764_color_slots_10.sql` folds data but keeps the
  constraint.
- What: the store allows 0-19 while `palette.TaskSlots` is 10. Go guards the patch and create
  paths, so only a path that bypasses them can write 10-19; `hueOfSlot` wraps modulo, so such a row
  would silently alias another task's colour.
- Fix: tighten to `BETWEEN 0 AND 9` the next time `ade_tasks` is rebuilt; not worth its own
  rebuild now.

### R5. Render-time recomputation in link boxes and banded rows

- Where: `apps/kira-space/frontend/src/ade/v2/links/AdeLinkStrip.vue:96-112` and `:237`
  (`v-for="box in boxes(s)"`); `packages/workbench/src/components/TabStrip.vue:444,456,457`
  (`hueFor(tab)` three times per tab); `apps/kira-space/frontend/src/repo/RepoList.vue:444,450,451`
  (`hueOfName(repo.color)` three times per row).
- What: `boxes()` re-chunks every section and allocates new box and block arrays on each strip
  render (popover open/close, edit toggle, focus moves), not only when sections change.
  `hueFor` calls `host.railColorFor` (a connection-store lookup) three times per tab per render.
- Failure: no visible defect at current sizes; avoidable work on every tab-strip and link-strip
  render.
- Fix: a `computed` that maps `links.sections` to boxes once; compute the hue once per tab/row
  (a per-render map or a small child component holding a `computed`).

### R6. Evidence specs keep before/after scaffolding as permanent visual tests

- Where: `apps/kira-space/tests/visual/links-redesign.spec.ts:6-10`,
  `apps/kira-space/tests/visual/colour-band.spec.ts:23-28`.
- What: headers describe a one-off before/after capture copied to `docs/v0.3.27/plans/...-shots/`,
  which the chapter close deletes. `links-redesign.spec.ts` still sends fields "the old UI ignores
  ... so the same file runs in both trees"; `colour-band.spec.ts` avoids `data-hue` selectors for
  the same reason, which weakens what the specs can assert now that only the new tree exists.
- Failure: after close the comments point at a removed directory and justify constraints that no
  longer apply.
- Fix: rewrite both headers as ordinary visual specs (what they guard), drop the dual-tree
  rationale, and use the new attributes where they make a selector sturdier.

## Dimensions with nothing real

- Migrations: `0113` follows the 12-step rebuild under `-- kira:foreign-keys off` (first line), no
  index or trigger on `ade_task_statuses` to recreate, rename keeps child FK text valid, mapping
  covers all 16 old names, `foreign_key_check` runs after; forward-only by design (older binaries
  refuse via `SchemaTooNewError`). `0112` is a one-statement update. Cost negligible.
- Link classification and face (`linkclassify.go`, `linkface.go`): host table precedence, kind
  overrides, found links (`isDocURL`), and every artifact path to the wire (`taskArtifacts`,
  `fileLinkLocked`, `editStoredLocked`) set category and face. `ParseBranchLink`/`Claims` read the
  gh discovery cache only, so per-artifact faces spawn nothing.
- Tier and section logic (`linkGroups.ts`): slot dedup, Jira dedup, main/related split and chunk
  arithmetic check out (6 -> 3+3, 10 -> 5+5, 11 -> 4+4+3).
- Agent worktree selector (`agenttools.go` `taskRow`/`findWorktreeRow`, `worktreeremove.go`):
  removal still acts only on the row's own linked worktree with the `mine` and busy checks.
- `fileservice` commit fix: stat of the temp inode before rename is correct for both the rename and
  the hard-link path; mode is set at temp creation.
- Repo rules: new components are `<script setup lang="ts">`, Tailwind utilities, shadcn-vue
  `Badge`/`Card`/`Popover`, VueUse `useEventListener`, TanStack Query for listings; no new store;
  no credential access; guard scripts updated to the colour module without loosening a check.
