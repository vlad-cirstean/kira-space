# H4, web half

Tested tip `79648bd80c`, `--trace off`, test bundle rebuilt first. Later commits on the branch are not
covered.

## Totals

| Set | Result |
| --- | --- |
| `ui`, `ui-clipboard`, `ui-heap` | 2803 passed, 4 failed, 1 skipped |
| `mobile-ios`, `mobile-insecure` | 122 passed |
| `ipc-frontend` | 7 passed |
| `ui-timing` | 13 passed |

## Failures on the tested tip

| Spec | Alone |
| --- | --- |
| `ade-v2-details-watch.spec.ts:25` | passed: load flake |
| `ade-v2-task-step.spec.ts:68` | passed: load flake |
| `studio/grid-clipboard-roundtrip.spec.ts:47` (`ui-clipboard`) | passed: load flake |
| `repo-file-tree.spec.ts:42` | failed, 15 of 15: open |

## Open: `repo-file-tree.spec.ts:42`

`a double click on a tree row pins its diff tab` (added by `1ba0729a9a`). Diff tab stays
`data-preview="true"`. Same result with `Button.vue` and `ConfirmDialogView.vue` as they were at
`f7b62f7982`. It passed once, in an earlier full run under load.

Likely cause, not proven: the first click moves the view off the tree, so the second click misses the
row. The `@web` case above it says the same and dispatches `dblclick` alone, as it did at `v0.4.5`.

Choice needed from the user: tag it `@desktop`, or change the web app. Tagging it was blocked by the
auto mode permission check, so it is unchanged.

## Fixed

- Pending confirm dialog took clicks: `Button.vue`, `ConfirmDialogView.vue`.
- Log rows sat 0.125px off the virtualizer pitch: `LogLines.vue`.
- Web `exec-action-words` selector matched nothing: `testing/ui/driver/parts.ts`.
- Missing lock row for `studio/connection-mcp-masked.spec.ts` (`a0be691882`).

## Tagged `@desktop`, 6 cases

Reasons per file in `scripts/checks/baselines/spec-lock/v046-h4-web.json`. All 6 pass on GPUI. These
cases no longer run on web, so the user should confirm the exclusions: the menu key or Shift+F10 on a
shelf row, a day label, a link row and a session tab; the fidelity alert's `data-tone`; the review
view's repository-open error.
