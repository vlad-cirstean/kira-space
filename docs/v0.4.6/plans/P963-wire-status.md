# P963 wire session status

- Required wire fields and the completeness check are landed: rebase. A new bound method or channel needs a recorded
  value. Mocks must carry every always-sent field.
- Left: review of packet C, fixes, `check:phase`.
- Failing with and without this change, not ours to edit: `graph-blank-rows.spec.ts:241`,
  `repo-graph-badges.spec.ts:133` (two), `:144`, `repo-graph-columns.spec.ts:241`,
  `studio/api-variables-matrix.spec.ts:288`, `studio/tab-window-move.spec.ts:516`;
  `kira-git-state` `working::tests::files_follow_the_selection` (not run on the chapter tip).
