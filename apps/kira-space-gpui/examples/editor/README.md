# Editor example

Tests whether `gpui-component` 1.1.0's `Editor` and `Diff` can stand in for Monaco in Kira. Experiment only:
nothing in the app imports it. Setup: `apps/kira-space-gpui/README.md`.

## Run

```sh
apps/kira-space-gpui/scripts/run-headless.sh editor <shot> -- <args>     # WM=openbox shows selections and carets
cargo run -p editor -- <args>                                 # real window, from apps/kira-space-gpui/
```

| Argument | Effect |
|---|---|
| `--file <path>` | Text to open. Default `testdata/orders.sql` |
| `--repeat-to <MB>` | Repeats the text in memory to that size |
| `--diff <path>` | Diff view: `--file` against this path, split |
| `--unified` | Diff starts unified |
| `--blame <line>` | Inlay text at the end of that line; in the diff, an annotation beneath that modified line |
| `--problem` | One error marker on the line after `-- broken` |
| `--readonly` | `Editor::readonly` |
| `--no-wrap` | Soft wrap off (default on, as in the app) |
| `--folding` | Fold icons on. Off by default, as in the app's look; needed for the `highlighted` metric |
| `--keys "<list>"` | Space-separated keystrokes, one per 120 ms, plus `text:<word>` typed per character |
| `--bench` | No window: prints pure tree-sitter parse time |
| `--dump <path>` | No window: writes the (repeated) text, exits |
| `--exit` | Quits after the script and the highlight finish, printing memory |

Stderr carries `metric:` lines (`read`, `state`, `first_frame`, `highlighted`, `patch`, `rss`) and, per scripted key,
`key:` lines with dispatch time, text length, cursor count, selection, find matches and problem count.
`first_frame` is the first `render` call, not the first paint. `highlighted` is the moment fold candidates exist,
the only public sign that background highlighting landed, so it appears only with `--folding`. Times run from process start.
Unknown argument or unreadable file: exit 2.

## Screenshots

`shots/editor-*.png`, 2050x1305 under openbox (title bar included), `driver=llvmpipe`. Each opened and read.

| Shot | Arguments | Shows |
|---|---|---|
| `editor-sql` | `--blame 5 --problem` | App syntax colours, line numbers, muted blame text after line 5, red squiggle under line 35 |
| `editor-select` | `--keys "down shift-down shift-end"` | Selection from line 2 to the end of line 3, caret at end |
| `editor-cursors` | `--keys "shift-alt-down shift-alt-down text:abc"` | `abc` typed on lines 1 to 3. Caret blink was off in this frame: the three carets show in `editor-undo`; `cursors=3` is printed |
| `editor-undo` | same, then `ctrl-z` | Original text, three carets on lines 1 to 3 |
| `editor-paste` | `--keys "shift-end ctrl-c end enter ctrl-v"` | Line 1 duplicated as line 2 |
| `editor-find` | `--keys "ctrl-f text:orders enter"` | Search panel with `2/8`, all matches shaded, `Aa` and whole-word toggles, no regex toggle |
| `editor-replace` | `--keys "ctrl-h"` | Search row plus a replace row with `Replace` and `Replace All` |
| `editor-5mb` | `--repeat-to 5 --keys ctrl-end` | Lines 177,389 to 177,423, coloured, caret on the last line |
| `editor-diff` | `--file orders.sql --diff orders-next.sql --blame 15` | Two panes, `6 unchanged lines` and `17 unchanged lines` fold rows, word emphasis on `customer`/`client`, blame block under line 15 on the right with a blank pad on the left |
| `editor-diff-unified` | same plus `--unified` | One pane, same folds and annotation |

Equal texts show "No changes" (checked once, not kept as a shot).

## Numbers

Software rendering (llvmpipe), 4 cores, debug build with dependencies at `opt-level = 1`, 2026-12-22. Window and
font start-up is about 200 ms of every figure. Parse and diff times are CPU only; the rest says nothing about a GPU.

| Text | Wrap | state | highlighted | pure parse | RSS |
|---|---|---|---|---|---|
| `0001_seed.sql`, 13 KB, 332 lines | on | 213 ms | 467 ms | 3 ms | 221 MB |
| same | off | 239 ms | 405 ms | | 200 MB |
| seed repeated to 5 MB, 130,476 lines | on | 200 ms | 1,752 ms | 751 ms | 380 MB |
| same | off | 255 ms | 1,746 ms | | 364 MB |
| `orders.sql` repeated to 5 MB, 177,422 lines | on | 234 ms | 2,490 ms | 1,675 ms | 471 MB |

- Wrap made no measurable difference for these texts (no long lines).
- 5 MB seed, scripted: `ctrl-end` 6.9 ms, one typed character 0.6 ms, undo 0.4 ms. Find `table`: first key (275,100
  matches) 46 ms, later keys 30 to 48 ms each, 11,790 matches at the end. RSS 402 MB after.
- 5 MB diff (`orders.sql` against `orders-next.sql`, both repeated to 5 MB, changes in every repeat): patch built and
  parsed on a background thread in 6.4 s split, 7.6 s unified. The window stayed up meanwhile ("Comparing"). The time
  excludes `DiffState` set-up and the first render of the result: not measured. RSS 369 MB.
- Not measured: scroll smoothness, typing lag on a GPU, CPU at idle, macOS.

## Gap table against Monaco

"PoC result" is what ran here. "Not tested" means no run and no screenshot.

| Behaviour | Monaco today | Library | PoC result | Gap | Cost |
|---|---|---|---|---|---|
| Selection, column selection | yes | yes | Keyboard selection across lines works (`52..110`, drawn). Column selection: not tested | none expected | - |
| Multi-cursor above and below | yes | yes, other keys | `shift-alt-down` twice gives 3 cursors, `abc` adds 9 bytes, one `ctrl-z` removes all and keeps 3 carets. `shift-alt-up`: not tested | keys | S |
| Add next occurrence (Ctrl+D) | yes | no binding | `ctrl-d` not handled, selection unchanged | build on `add_selection` | S |
| Comment toggle, move line | yes | no binding | `ctrl-/` and `alt-up` not handled | build | S |
| Undo, redo | yes | yes, 1,000 steps | Undo works. `ctrl-shift-z` works after one `bind_keys` line; `ctrl-y` works by default. Step limit not tested | `ctrl-shift-z` binding | S |
| Undoable external replace | `replaceAsUndoableEdit` | `replace_all` | Not tested | none expected | - |
| Find, replace | yes, regex | yes, case and word | Find works: `2/8`, matches shaded, 11,790 matches on 5 MB in under 50 ms per key. Replace row appears; no replace was run. No regex toggle | no regex | M |
| Clipboard | yes | yes | Copy then paste inside the process works (+51 bytes, line duplicated). Cut and between processes: not tested | none expected | - |
| `SHORTCUTS` chords | `addCommand` | `KeyBinding` and actions | Not tested; the `Redo` binding shows the mechanism | map the registry | S |
| SQL highlighting | Monarch | tree-sitter | Keywords, strings, numbers, comments, functions, parameters and `CASE` colour from app tokens. Columns take the name colour, shared with identifiers and tables: our capture mapping (`src/syntax.rs`), equal to the app, where `--kira-syntax-name` is one colour too. Broken statement tolerated. One generic dialect | capture renames, one generic dialect | M |
| Mongo, Redis languages | own tokenizers | no grammar | Not tested | write or drop | L |
| Other languages | JSON, XML, YAML, Markdown, JS | a feature per grammar | Not tested | not tested | S |
| Readonly | yes | yes | Typing rejected, select all and copy work | none | - |
| Problem markers | markers | `Diagnostic` | Squiggle drawn; count stays 1 across typing because the example pushes again on each change. Hover message: not tested | push again after each edit | S |
| Completion, hover | providers | providers | not built | port sources | M |
| Overflow widgets | container element | drawn in window layer | Find panel and diff annotation draw inside the window; popups outside the window: not tested | none expected | - |
| Inline blame | injected text on cursor line | `InlayHint` | Muted text after a fixed line, not editable. Follow-the-cursor, hover and menu: not built | no cursor refetch, menu or hover on it | M |
| Reveal in graph menu | action in editor menu | own context menu builder | not built | wire action | S |
| Side-by-side and inline diff | yes | yes | Both work from two texts through a unified patch; word emphasis; syntax colours | patch bridge, own thread | S |
| Fold unchanged | yes | yes | `6` and `17 unchanged lines` rows | none expected | - |
| Blame inside diff | end of line | block beneath line | Block under the modified line, other pane padded; folded line anchors stay hidden (plan finding, not rerun) | no end-of-line slot | M |
| Find inside diff | yes | not seen | Not tested | build | M |
| Review threads | view zones | `DiffAnnotation` | Same mechanism as the blame block, one annotation; many, resize, height cap: not tested | resize and height cap | S |
| 5 MB open | chunked fill | whole text | Opens in 0.2 s, colours after 1.7 to 2.5 s (software, debug), 364 to 471 MB. Lines over 10,000 bytes lose colour (plan, source) | fill from numbers | - |
| Accessibility | yes | text up to 1 MB | Not tested | | - |

Beyond the table:

- Without a window manager the window is never "active": selections, search shading and carets are not drawn
  (`element.rs` paints them only when the window is active). Typing and printed state still work.
  `run-headless.sh` takes `WM=openbox` for that.
- `CASE`, `WHEN`, `THEN`, `ELSE` colour as keywords with `@conditional` renamed to `@keyword`; the plan expected they
  would not. Cause of the earlier miss not found.
- `Diagnostic` and `DiagnosticSeverity` come from `gpui_component::highlighter`, not `input`.

## Owner commands on real hardware

Needs `apps/kira-space-gpui/README.md` setup. On macOS or a Linux desktop with a GPU, from `apps/kira-space-gpui/`:

```sh
cargo build --release --locked -p editor
./target/release/editor --bench --repeat-to 5
./target/release/editor --folding --repeat-to 5 & pid=$!
sleep 10; ps -o rss=,%cpu= -p $pid          # idle after highlight
# scroll and type for 20 s by hand, then
ps -o rss=,time= -p $pid; kill $pid
```

Save the 5 MB text for the app comparison: `./target/release/editor --repeat-to 5 --dump /tmp/five.sql`. Open it in
Kira Space and read the same two columns for its main and WebView processes. Report scroll smoothness and typing
lag by eye. Do not compare against the container numbers. If `CARGO_TARGET_DIR` is set, the binary is there.
