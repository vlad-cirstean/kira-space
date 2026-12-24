# P962 review, packet O1 (step 0b: frozen crates and test harness)

Base `5650ae0ac~20`, tip `b71d4fe55`, limited to the step 0b commits: 397e99277 f336e0340 3343c4646
0c9fb5def 7e3c98ace b20352f28 a28849d21 3ebd87e2b 961416602 cf495fb39 cc9826cd3 32303dbe1 269d4b116
1e1ef6681 e86c515e1 b71d4fe55. Read against web originals and `gpui-base` 1.1.0. Nothing built or run.

5 important, 6 normal, 4 minor. `C` is `apps/kira-space-gpui/crates`.

Fix before lanes merge: 1, 2, 3, 4 (field table and suggest field, users A, D, F). 5 can follow:
its fix stays inside `kira-markdown`. Of the rest, 6 and 7 only add setters, but lanes need them
early.

## Important

1. **Field table cannot carry a host's own row data.** `C/kira-ui/src/forms/field_table.rs:20`,
   `:37`, `:231`. `FieldRow` is fixed to name, value, description, enabled. `FieldsChanged` says
   neither row nor kind of change. Form-data rows also hold kind, path, file name, size and content
   type (`FormDataTable.vue:37-49`). After `remove(at)` host sees one row fewer and cannot tell which
   went when two rows read the same (two blank-valued `file` parts). A file's path then belongs to
   the wrong part. Web table is generic over its row. Needs signature change: row id in `FieldRow`,
   or an event with index and operation.
2. **Field table and suggest field drop line breaks and tabs from saved values.**
   `field_table.rs:173`, `:94`, `:128`. Cells are single-line `InputState`; `default_value`
   removes `\n`, `\r` and `\t` (`gpui-base` `input/base/state.rs:1821`, `:5069`). `rows()` reads the
   stripped text for every row. Editing one row therefore rewrites every other row that held a line
   break: a multi-line form value is saved joined on one line. Web cells are textareas
   (`FieldRowsTable.vue:269`, `:304`, `:318`) and keep them. Long values also do not wrap and grow
   (`grow` at `:257`, `:290`).
3. **Accept after a caret move replaces wrong text.** `C/kira-ui/src/forms/suggest.rs:146`, `:225`.
   Offers are recomputed on `Change` only; End, Home, arrows and a click leave list and `from`
   as they were. Accept then replaces `open.from..cursor`. Text `{{ho}}/users`, caret after `ho`:
   End, Tab deletes `}}/users`. Home, Tab replaces the text before the word. Web recomputes on
   keyup and click. Hits every user, grid WHERE and ORDER BY boxes included (old grid code had the
   same gap).
4. **Right arrow sends focus to an input that is not drawn.** `field_table.rs:292`, `:337`. `step`
   focuses the row's own value input even when `value_cell` replaced it. On a form-data file row,
   Right at the end of the name, or Up and Down through the value column, moves the keyboard to a
   hidden input. Next keys go nowhere visible. Web steps through rendered inputs only.
5. **Reading flavour breaks reference links and footnotes.** `C/kira-markdown/src/source.rs:134`,
   `view.rs:133`. Document is cut at every heading and each piece is parsed alone. `[text][ref]` with
   its definition at the file's end, the usual place, shows as literal text in every other section.
   Same for footnotes. Text selection also stops at each heading. Web renders one document.

## Normal

6. **Suggest field hides its input's options.** `suggest.rs:438`. It draws a bare `form_input`: no
   `label`, `size`, `invalid`, `disabled`, all of which `FormInput` has. Web passes `invalid` in
   `FilterToolbar.vue:176` and `ScriptBodyField.vue:53`, and a name everywhere. Field table's name,
   value and description cells have no accessible name either; web sets them
   (`FieldRowsTable.vue:255`, `:288`, `:319`), so `getByLabel` finds none. Not offered: `prefix`
   (WHERE, FILTER, SORT) and `language` colouring, used by `FilterToolbar.vue` and
   `DocumentFilterRow.vue`.
7. **Find bar has no invalid state.** `C/kira-ui/src/panel/frames.rs:575`. Web marks the input for a
   half-typed regex (`FindBar.vue` `invalid`, `ResponseFindBar.vue` `findQueryIsInvalid`). D4 cannot
   show it without a new setter.
8. **Two find bars.** `C/kira-data/src/find.rs:302-411` still draws its own input, count, previous,
   next, three toggles and close beside `find_bar`. Ids already agree (`<prefix>search` plus `-bar`,
   `-input`, `-count`, `-prev`, `-next`). Plan row "Find in a view" moves `FindHost` to `kira-ui`;
   `requests-P962.md:10` leaves it in `kira-data`. They have drifted: toggles read
   `Aa`, `ab`, `.*` in one and icons in the other. `find_bar` needs a slot for extra controls
   (filter rows, scope, notes), then this bar can go.
9. **Marks the specs ask for are missing.** Field table's container is an element id, not a mark
   (`field_table.rs:383`), and reads `<prefix>-table`: `http-request.spec.ts:330`, `:377` want
   `http-headers-table`, `grpc-request.spec.ts:1098`, `:1126` want `grpc-metadata-table`. Hover card
   is marked `tooltip` (`suggest.rs:380`); `api-ui-consistency.spec.ts:314`, `:788` want
   `autocomplete-hover`. D cannot pass these without a change here.
10. **Diagram tests lost with `mermaid.spec.ts`.** Deleted by b20352f28 (166 lines: fill, line and
    text colours of six diagram kinds, bad input, zoom, refusal). Left are two unit tests:
    init and theme override, outside reference (`C/kira-markdown/src/render.rs:151`, `:168`). None
    draws a sequence, class, state, er or journey diagram, and 3ebd87e2b then changed the layout
    engine. A kind that stops drawing goes unseen.
11. **Suggest key does nothing.** `suggest.rs:186`. `list_all` has no caller and `editor.suggest`
    (`C/kira-core/src/shortcuts/generated.rs:107`) is not bound in the field. Web handles it inside
    the field, so Ctrl+Space works for every user.

## Minor

12. **`auto_close(false)` also stops wrapping a selection.** `suggest.rs:427`. Web always wraps
    (`wrapSelectionOnType`); only pairing is optional. Prose fields lose select, type `"`.
13. **Tints are not clipped.** `suggest.rs:324-344`. Rectangles from `range_to_bounds` are painted
    with no overflow mask and that call does not clip to the input. A variable scrolled out of a long
    URL can paint its tint over the neighbouring control. Web overlay is `overflow-hidden`. By reading
    only; check on screen.
14. **`set_text("")` on a new view never reports `Ready`.** `C/kira-markdown/src/view.rs:86`. Early
    return on equal text. A host that waits for `Ready` to restore scroll waits forever on an empty
    document.
15. **Diagram size goes wrong on another screen.** `C/kira-markdown/src/diagram.rs:71`, `:143`.
    Raster uses the scale at creation, layout divides by the scale now. Moving the window from a 2x to
    a 1x screen doubles the picture.

## Checked, nothing found

Test harness: `serveService` on both drivers, time zone and locale through `Open`, border side
colours, window names, renamed `run-row` and `restore-row` attributes (state still asserted), pending
case removed by cf495fb39 (real assertions). No assertion loosened. `kira-core` actions and slices,
content windows, `save_error` against `SaveConflictAlert.vue`, approval parts (pure move), markdown
source neutralising, dropped diagram pictures (gpui frees them).
