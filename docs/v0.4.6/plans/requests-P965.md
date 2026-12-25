# P965 requests

One line each: need, wanted owner, blocked slice, status. Only the owner edits a frozen crate.

## L4 API and variables

- `kira-ui` `SuggestField`, `form_input`, `search_field`: data font and placeholder size and inset as the web's; placeholder of the matrix new-name and filter inputs draws 1.5 px smaller and 10 px right. Looks `*variables*`, `http-request-view`. Open.
- `kira-ui` `segmented`: the web's bordered group (`grpc-tls-toggle`, response Pretty/Raw). Looks `grpc-request-view`, `http-request-view`. Open.
- `kira-ui` `FieldTable`: row height (web params row 20 px, GPUI about 33 px). Look `http-request-view`. Open.
- `kira-ui` radio control: the matrix environment activate is a 14 px radio on the web, a 22 px icon button here (`matrix-activate-*`). Open.
- `kira-editor` `Editor`, `DiffView`: no active-line fill on read-only panes, line number column and inline diff marks as Monaco's (`editor-*`, `diff-*`). Owner L1. Open.
- `kira-ui` or shell: request views lack the web's run-state dash between Send and the tool buttons (`run-state`). Open.

## L1 data

- `kira-ui`: add the engine brand icons the web's `EngineIcon` draws; the tree and the view heads show a generic glyph.
- `kira-ui`: the toggle group used by the page-size picker is 32px high; the web's is 22px.
- `kira-ui`: toolbar icons draw at 12px; the web's at 13px.
