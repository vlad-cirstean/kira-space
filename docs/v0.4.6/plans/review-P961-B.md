# P961 stream B review packets

- B-1 (partial): base `81d6743f3`, tip `6da4d695c`, slices B1 in part plus the B2 transaction and explain rules, tier High, web lines about 1614 ported in full (editor component sources in part). Left pending: all 70 stream specs, no key deleted from `gpui-pending.json`.

## Left in B1

- Regex find bar: needs own UI in `kira-editor` over the `regex` crate. Find in the diff view: same bar over `Diff` decorations.
- SQL highlight renames (manifest request filed), Redis tokenizer.
- Blame at line end: no wave 1 consumer; needs the gap below closed.

## Left in B2 and B3

- B2 whole (console view, run, results, copy, menu): needs A1 (`execute`, frame decode, grid) and F1 connect on the chapter branch.
- B3 whole except the explain gate: completion, hover, diagnostics, format, plan view, saved queries, schema tab.

## gpui-component editor gaps

- Find is literal only: no regex.
- No add-next-occurrence, comment toggle or line move; no ctrl-shift-z redo on Linux. Closed in `kira-editor`.
- No snippet completions. `kira-editor` puts the text after `$0` in as a second edit.
- Inlay hints are read again only after a text change (`gpui-base`, not vendored), so a hint cannot follow the caret.
- Completion menu and hover card take no marks: vendor patch requested, not served. Specs on `suggest-widget`, `editor-list-row`, `editor-hover` wait on it.
- Lines are drawn inside the element: `editor-lines` marks the whole text area with its gutter; no `editor-line` or `editor-line-numbers` mark.
- Diff view has no find.
