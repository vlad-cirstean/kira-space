# P966: Proof screenshots in the native app

Spec row: `docs/v0.4.6/SPEC.md` P966: "proof screenshots are drawn from the step data into PNG in the background (no
window capture, no test-only GPUI feature); Copy all and Save keep working". Audit: `P962-red.md` "Ten pending cases",
`P962-port-audit.md` F1. This plan covers only the screenshot part of P966.

Planned against `0233959469`. `G/` is `apps/kira-space-gpui/crates/`, `W/` is
`apps/kira-space/frontend/src/studio/proof/`, `B/` is `apps/kira-space/internal/bridge/`.

## 1. Goal and done-when

1. Title bar has Copy screenshots / Save screenshots with its menu, status strip and location items, as on the web.
2. Each image is drawn from step data off the main thread. No window capture. No `test-support` feature.
3. The 8 keys below leave `scripts/checks/baselines/gpui-pending.json`. Spec files keep every assertion.
4. New native spec (section 7) proves the picture shows what the window shows.

| Pending case (`apps/kira-space/tests/ui/studio/`) | What it needs |
|---|---|
| `proof-copy-all`: copy puts every tab on the clipboard | `data-mode="copyAll"`; one open, 3 adds as PNG in tab order with web file names, 1 commit, 1 close; status "Copied 3 screenshots", tone `copied`; tab 1 stays active |
| `proof-copy-all`: menu saves when copy is the default | `proof-shot-more`, `proof-shot-save-all`; 3 `SaveJpegTo`, no clip open |
| `proof-copy-all`: failed copy leaves nothing open | commit error text in the strip, tone `error`, 1 close |
| `proof-copy-all`: without multi-image clipboard save stays default | `data-mode="saveAll"`; menu has `proof-shot-copy`, no `-copy-all`, no `-save-all` |
| `proof-window`: missing location saves nothing | `OpenShotFolder` error in the strip, 0 saves, dismiss removes it |
| `proof-window`: saving does not wait on a failed step | step 2 read fails, still 3 files: its image draws the load failure |
| `proof-stale`: Reload is off while a screenshot runs | Reload disabled during the run, enabled after, strip stays |
| `proof-task-band`: title bar structure | `proof-shot` first in `window-actions`, `proof-delete` last |

Other 6 keys in the baseline (`ade-v2-*`, `graph-blank-rows`, `ui-leftovers`) are not part of this plan.

## 2. What each image contains

Same box as `proof-centre` on screen, at window scale, opaque `BG`. Top to bottom:

1. Stale strip, words only, no Reload button (web `data-shot-skip`).
2. Session summary, capped at `PREVIEW_BOX_H`.
3. Tab chips, with the drawn step selected.
4. Header: view icon, description (wraps), source badge.
5. Query: syntax colours, wrapped, up to 240 px, at saved query scroll.
6. Result at saved scroll, selection and column widths: grid, documents (all open), key-values, Markdown with tables and
   Mermaid, image (fitted, never upscaled), bad image, unreadable data, failed read.
7. Cell editor dock, when that step has a cell open.

Each step is read and drawn alone. Shown tab never changes (web walks the tabs and restores).

## 3. Reuse search

Searched with `codegraph_explore` (shot methods, proof window, merman and resvg use, clipboard, split buttons, editor
highlights, grid widths, document list, host calls), `primitives.md`, `families.ts`.

| Found | Verdict |
|---|---|
| `Window::render_to_image` | No. Window capture, only under `test-support`; `lint:crates` refuses the feature |
| gpui `SvgRenderer` (`cx.svg_renderer()`), used off the main thread by `kira-markdown/src/diagram.rs` | **Use.** SVG text to pixels. Has bundled and system fonts, emoji fallback, `data:` images. `Clone` and `Send` |
| gpui `TextSystem::line_wrapper`, `advance` | **Use.** Wrap and cut text with the app's own fonts, off the main thread |
| `merman` 0.13.1 through `kira-markdown/src/render.rs` `svg` | **Extend.** `pub(crate)` today. Already sanitised, size-capped, no outside references |
| `kira-markdown/src/source.rs` `blocks` (prose, table, Mermaid) | **Extend.** Same split and escapes as the window, so untrusted Markdown gets one treatment |
| `EditorLanguage::highlights` (`kira-editor/src/lib.rs:97`) | **Use.** Colours by byte range. Needs `App`: main thread |
| `kira-data/src/proof/page.rs` (`table`, `entries`, `documents`) | **Use.** Pure step-data readers |
| `kira-data/src/doc_list.rs` `docs_of`, `Doc::root`; `keyvalue.rs` | **Use** for data. Their views are elements, so drawing is new |
| `kira-data/src/proof/saved.rs` `ViewStates` | **Use.** Scroll, selection, widths, open cell per step |
| `kira-grid` `drawn` (public); `measured`, `floor_headers`, `row_height`, `GUTTER` (`view.rs`, private) | **Extend.** One public `natural_widths(source)` and `metrics`; never copied numbers |
| `kira_ui::icon::codicon` (SVG bytes), `tokens::{colours, lengths}`, `Colour::hex` | **Use.** Nested icon SVG, theme values |
| `kira-git/src/toolbar.rs` `split` (private; pull and push) | **Extend.** Moves to `kira-ui` as shared `split_button`, git takes it. Third and fourth copy otherwise |
| `open_menu`, `MenuItem` (`kira-core`), `alert` strip, `tooltip_card`, `announce`, `AsyncAction`, `Debounce` | **Use** |
| `ProofService` shot methods (`B/proofclip.go`, `B/proofshots.go`), wire types in `kira-wire/src/generated/bridge.rs` | **Use as is.** No Go or wire change. Flow tests exist: `internal/flows/proofflow/{clip,shots}_test.go` |
| `ProofClipboard.WriteImages`: macOS pasteboard inside the backend (`cmd/kira-backend/clipboard_darwin.go`), one image through the shell elsewhere | **Use** through `CommitShotClip` |
| `ClipboardItem::new_image` (used in `kira-app/src/host.rs`) | **Use** for "Copy this tab" |
| `W/screenshot.ts`, `useProofScreenshot.ts`, `ProofScreenshotMenu.vue`, `ProofShotStatus.vue` | Port rules, names and texts. `modern-screenshot` itself needs a DOM |

### Libraries

| Library | Licence | Verdict |
|---|---|---|
| `image` 0.25.10 | MIT or Apache-2.0 | **New direct dependency** of `kira-data`, already locked, `default-features = false`, `png` + `jpeg` (gpui turns both on). Encodes both formats |
| `resvg`/`usvg` 0.49.0 (Apache-2.0 or MIT), `tiny-skia` 0.12.0 (BSD-3-Clause) | open | Reached through gpui. Direct use needs a second font database and fallback |
| `cosmic-text` 0.19.0 | MIT or Apache-2.0 | Not in the macOS build. Second layout engine beside gpui's |
| `png`, `zune-jpeg` | open | `image` writes both; `zune-jpeg` only decodes |

No new package enters `Cargo.lock`.

## 4. Design

### Drawing: `G/kira-data/src/proof/shot/`

- `canvas.rs`: builds SVG text. Calls: `rect`, `line`, `text` (one drawn line of coloured runs), `picture` (`data:` only),
  `nested` (icon or diagram SVG), `clip`. Only this file writes SVG syntax. It escapes every string, drops characters XML
  forbids, and takes no address from the caller.
- `words.rs`: wraps and cuts coloured runs to a width with `LineWrapper`. Keeps byte ranges, so syntax colours and bold
  survive wraps. Expands tabs. Each run gets its own measured x.
- `frame.rs`: section 2 items 1 to 5 and 7. Heights stack; result takes the rest, as in the window.
- `result.rs`: one function per step view. Draws only what is inside the visible box, so cost follows the pane size,
  not the row count.
- `prose.rs`: Markdown blocks from the new `kira-markdown` seam. Headings, lists, quotes, code, tables, inline styles;
  sizes from the same constants the window uses.
- `encode.rs`: SVG to `RenderImage`, blue-green-red to red-green-blue order, PNG or JPEG quality 92. File name rule of
  `W/screenshot.ts`: `NN-slug.ext`, NFKD, max 80 characters, fallback `proof`.

Pixels exist once per step. PNG for Copy and Copy all. JPEG for Save, because `SaveJpegTo` checks for JPEG and the pending
cases assert it.

### Threads

1. Main thread builds an owned, `Send` input: pane size, scale, summary, tabs, translated words, `ViewState`, stale state,
   query with its highlights.
2. `cx.background_spawn` parses step data, lays out, renders, encodes and does base64.
3. Main thread sends the bridge call. Next step starts after it: at most one image in memory.

`Doc`, `PageSource` and `OnceCell` are not `Send`: build them inside the background closure from the owned step.

### Run: `G/kira-data/src/proof/shot/run.rs`, entity `ShotRun`

- State: capability answer, location, one `AsyncAction`, last outcome. `running()` is the only flag; it reads the action.
- One run at a time. Read each step with `PROOF_SERVICE_STEP`; failed read draws the failure text.
- Copy all: open clip, add each, commit, close. Close always runs, also on failure. Close errors are logged.
- Save: open folder, save each, close. A failure part way keeps written files and says count, total and error.
- Before a run, wait for `ViewStates` to load and flush the shown step's pending state, so scroll is current.
- Success strip leaves after the web's `shotSavedStatus` time, through `Debounce`. Error strip stays. Outcome is announced.
- Window closed mid-run: owned task drops; background close call still goes out.

### Controls: `G/kira-data/src/proof/shot/controls.rs`

- `split_button` in the title bar, first action. Mode and menu rules of `ProofScreenshotMenu.vue`. Same test ids, icons and
  `studio.proof.shot.*` texts (already in the catalogue).
- Strip: `alert(..).strip(true)` with `data-tone`, Reveal and dismiss.
- `ProofWindow` hooks: add button, strip, `running()` disables Reload, `changed()` waits while running and then rereads once.

## 5. Files

| File | Edit |
|---|---|
| `G/kira-data/src/proof/shot/{mod,canvas,words,frame,result,prose,encode,run,controls}.rs` | new |
| `G/kira-data/src/proof/mod.rs` | hooks, about 40 lines |
| `G/kira-data/src/proof/{step,saved}.rs` | share the view-to-format rule and query height; expose flush. Small |
| `G/kira-data/Cargo.toml`, `apps/kira-space-gpui/Cargo.toml`, `Cargo.lock` | `image` |
| `G/kira-markdown/src/{lib,render,source,sanitize}.rs` | public `proof_blocks`, `diagram_svg`, `refuse_external`; shared prose sizes |
| `G/kira-grid/src/{lib,view}.rs` | public `natural_widths`, `metrics` |
| `G/kira-ui/src/controls/split_button.rs`, `controls/mod.rs`, gallery entry | new shared button |
| `G/kira-git/src/toolbar.rs` | pull and push use it |
| `apps/kira-space-gpui/specs/proof-shot.spec.ts` | new |
| `scripts/checks/baselines/gpui-pending.json` | drop 8 keys |
| `scripts/dedup/families.ts`, `docs/architecture/primitives.md` | rows, section 8 |

## 6. Order, and staying clear of the N7 writer

N7 (`P965-screens.md`) owns `G/kira-data/**`, `proof/**` included: confirms, read states, list rows. Its first part is on the
chapter branch (`e2efb57852`). Sites it still edits: `proof/mod.rs` (`ask_delete`, `query_failed`), `proof/step.rs` (entry
rows, failed read).

1. **Step A, any time.** Touches no file N7 edits: `kira-ui` split button and git, `kira-grid` and `kira-markdown` seams.
   `kira-ui` and `kira-git` may have their own writer then: check first, hunks are additive.
2. **Step B, any time.** New files under `proof/shot/`, plus `Cargo.toml`. Only shared line in `proof/mod.rs` is `mod shot;`.
   Unhooked code fails the dead-code lint, so B stays on its branch and does not land alone.
3. **Step C, after N7 lands.** Rebase on N7. Then hooks in `mod.rs`, small edits in `step.rs` and `saved.rs`, spec, baseline,
   docs. Failure text comes from N7's read-state block, not from an older helper.

One writer, in order. Drawer and run share one input type, so splitting saves nothing. Conflict in a file N7 owns: keep
N7's side and place the hook again.

Commits: split button; grid and markdown seams; canvas, words, encode; frame and results; run and controls; spec, baseline
and docs.

## 7. Tests

- 8 pending specs, unchanged, on both drivers.
- New `proof-shot.spec.ts` (native). Mock shot methods as `proof-copy-all.spec.ts` does. One step per view, one with
  scroll, selection and an open cell editor. Decode the image: size is the `proof-centre` box times scale; picture matches
  a driver screenshot of the box by the measure of `diffClipboardImage` (`tests/ui/studio/support/proof.ts`: mean error and
  share of far-off pixels). That helper decodes in a browser page: split out the measure, decode natively with ImageMagick,
  as `specs/look/compare.ts` does for its picture pairs. Set bounds from the first run, then seed a break (drop scroll,
  swap font) and see it fail. Two text renderers differ at glyph edges, so the web's bounds may not hold.
- After that, try the 4 `@web` screenshot cases of `proof-window.spec.ts` on the native driver. Drop the tag of each that
  passes unchanged.
- Rust unit tests, hard logic only: `words.rs` (wrap across coloured runs, wide characters, unbroken long word, tabs) and
  `canvas.rs` (hostile cell text stays text; no file or web address reaches the renderer).
- Backend half exists in `proofflow`. No Go change, no new flow test.
- By hand on macOS, once: Copy all pastes several images; Save writes files; Reveal opens the folder.

Stream-end set: clippy and tests of `kira-data`, `kira-grid`, `kira-markdown`, `kira-ui`, `kira-git`; the 4 proof specs, new
spec, git toolbar specs; `lint:rules`; `lint:crates`.

## 8. Guards and primitives rows

- Row "Split button (GPUI)": `kira-ui/src/controls/split_button.rs`. Family `gpui-split-button`: `icon("chevron-down")` with
  `ButtonSize::KiraIcon` in one chain outside `kira-ui`. Check it hits only the 2 git sites before and 0 after; if noisy,
  row only.
- Row "Picture drawn from data (GPUI)": `kira-data/src/proof/shot`. Extend for another off-screen picture; move `canvas`,
  `words` and `encode` to a shared crate with the second user.
- Family `gpui-svg-text`: hand-written `<svg` or `<text` string in a crate other than the canvas and `kira-markdown`. It
  protects the escaping rule.
- Extend the Markdown row with the new seam, the grid row with `natural_widths`.

## 9. Risks

| Risk | Answer |
|---|---|
| Fonts: SVG text uses another face than the window | Name the bundled families (Inter, JetBrains Mono), as diagrams do. New spec catches a fallback face |
| Wrapping: gpui measures, `resvg` draws; widths can differ slightly | Each line and run placed at measured x, clipped to its cell. Error never adds up over a line |
| Markdown lays out a little differently from the window's text view | Same blocks and sizes. Scroll offset is clamped to drawn height. Largest visual risk: do it last, compare first |
| Size: `SvgRenderer` caps a side at 8192 px and only logs | Pane at scale 2 stays below. Compute the scale so the longest side fits, before drawing |
| Size: 64 MiB limit per shot in Go | Pane-sized image is far below. Backend error reaches the strip |
| Untrusted data: `usvg` reads local files for plain `href` | `canvas.rs` writes only `data:` addresses. SVG step images are first turned to pixels by gpui, as in the window. Unit test |
| SVG step image itself names a local file | Same as the window today. Refuse any `href` other than `#..` or `data:` before drawing. `sanitize::refuse_external` allows only `#`: give it that option |
| Background thread: large step blocks others | One step at a time, visible rows only. Main thread only builds input and runs highlights |
| Highlighting a huge query on the main thread | Cut the query to what can show in 240 px from the saved scroll, before highlights |
| Drift: window look changes, picture does not | Shared constants and new spec |

## 10. Size

Large. About 1,900 lines of Rust: canvas, words, encode 450; frame 300; results 500; prose 300; run and controls 350. Plus
about 150 lines of seams and 200 of spec. No Go, no wire, no web change.

## 11. Open questions

1. **Save format.** Owner's words say PNG. Backend method and pending cases say JPEG for Save. Plan keeps JPEG on Save and
   PNG on Copy. PNG for Save means a new Go method, wire change and changed specs.
2. **Visible part or whole result.** Plan keeps web behaviour: picture shows the pane at its saved scroll. Whole length
   would be easy with this drawer, up to 8192 px, but changes what the feature does.
