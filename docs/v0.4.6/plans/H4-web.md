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
| `repo-file-tree.spec.ts:42` | failed, 15 of 15: tagged `@desktop` |

## Open

Nothing open. `repo-file-tree.spec.ts:42` is settled: tagged `@desktop`, owner approved.

`a double click on a tree row pins its diff tab` (added by `1ba0729a9a`) fails 15 of 15 on the web UI,
which P968 removes. The web diff tab stays `data-preview="true"`. It passed once, in an earlier full
run under load. Likely cause, not proven: the first click moves the view off the tree, so the second
click misses the row. Web pinning stays covered by the `@web` dblclick-event case beside it.

## Fixed

- Pending confirm dialog took clicks: `Button.vue`, `ConfirmDialogView.vue`.
- Log rows sat 0.125px off the virtualizer pitch: `LogLines.vue`.
- Web `exec-action-words` selector matched nothing: `testing/ui/driver/parts.ts`.
- Missing lock row for `studio/connection-mcp-masked.spec.ts` (`a0be691882`).

## Tagged `@desktop`, 7 cases

Reasons per file in `scripts/checks/baselines/spec-lock/v046-h4-web.json`. All 6 older cases pass on
GPUI. The user delegated decisions of this size, so the exclusions are settled: no case removes a
feature from the web app. Checked against the web source: the link row, day label and session tab have
no menu-key handler, the shelf row has none either, the fidelity alert has no `data-tone`, and the
review view's `repo.list` is answered locally. A real Chromium may raise `contextmenu` for Shift+F10
by itself; the WebKit test browser does not. The seventh case, the tree row double click, was approved
by name.

Web coverage lost with the six, beyond the missing behaviour, since each tag covers a whole case:
Enter on a shelf row; Enter, Space, Esc and Alt+Down on link rows; the session tab menu order; the
`http2` text, masking note and masked request text.
