# UI conventions

UI rules every surface follows: copy, i18n, consistency, pickers, uniformity.

### Copy and i18n (P265)

- All user-visible text lives in one catalog, packages/theme/src/i18n/en.json; vue-i18n 11 (Composition API, JIT compile, no eval) is the runtime.
- English ships; a new locale is a second file next to en.json, and Go reads the same file for native text.
- t(key, params?) is a global typed function; MessageKey is every leaf path of en.json, so an unknown key fails vue-tsc/tsgo. A numeric params.count formats with locale digit grouping and selects the plural branch.
- Components must import t from '@theme/i18n'; never use $t, and never use useI18n() outside the i18n folder (U68).
- CatalogText puts an element inside a sentence via named slots, so a sentence never splits across literals. Import it from '@theme/i18n/CatalogText.vue', not the index, because the index must stay free of .vue so workers and Node test code can import it. It needs app.use(i18n).
- app.use(i18n) runs at every createApp site: Studio, Space, mobile, git-ui mount(), bootstrapShell, Monaco review zones.
- Never call t() at module scope; it runs at render or call time (U70). In hot paths (SlickGrid formatters, virtual rows, Monaco decorations) resolve once per setup or render pass, never per cell.
- Never translate values that drive logic (enum values, status ids, persisted strings, testids); translate only the label shown for them.
- In test builds (Studio and Space, under __KIRA_DEBUG_HOOKS__), installCopyTestHook() sets window.__kiraSetLocale('en' | 'pseudo'); pseudo wraps each message as ⟦…⟧. Mobile has no test hooks, so the static guard covers it.
- packages/workbench/src/testing/ui/copyCoverage.ts (setPseudoLocale, expectCatalogText) fails on visible letters outside a pseudo-locale marker.
- Catalog keys follow <namespace>.<area>.<surface>.<element>.<role>, camelCase segments, depth 3-6, named for meaning and never for the English text.
- Key namespaces are: automations, backend, common, docker, format, git, mobile, shared, space, studio, theme, workbench.
- Key roles are: label, tooltip, aria, placeholder, title, option, status, announce, confirm, body, hint, description, emptyHint, error, empty, loading, example.
- Confirm dialogs use the key group <surface>.<x>Confirm.{title,body,confirm}. Identical text is one key (C3). Shared vocabulary goes in common.*, or <namespace>.common.* inside a module; format.* holds behaviour/format.ts word templates.
- Use sentence case everywhere (capitals only for first word, proper nouns, acronyms); the native macOS menu (backend.menu.*) is title case.
- Use the single character … on an action only when it opens a dialog or picker needing more input. Loading text always ends with …; placeholders never do.
- No trailing period on labels, buttons, menu items, tooltips, titles, placeholders, options, status words or announcements. Sentences (body, hint, description, emptyHint, error) end with a period. Confirm titles end with ?.
- Use typographic quotes “ ” around a named instance and ’ in contractions; no straight quotes.
- Use contractions can’t, couldn’t, isn’t; the words cannot and could not are banned. Use British spelling (colour, cancelled, behaviour).
- Copy must not use &, (s), e.g., an Error: prefix, or OK/Yes/No buttons (use the verb). Use ' — ' between clauses and ': ' before backend error detail.
- Counts with a noun are plural messages with {count}; sizes, dates and durations come from behaviour/format.ts.
- Name placeholders in camelCase; a user-provided name in prose is “{name}”. Resolved script variables keep VarText inside a CatalogText slot. Never build a string by concatenating translated parts.
- Join policy: fragments are one message (a unit, label prefix, parenthetical, arrow, separator or added punctuation goes into a site message with placeholders or a pair message: common.dotPair, common.withDetail, common.commaPair, common.dashPair). Whole sentences join through joinSentences() from @theme/i18n, since the sentence separator is locale-dependent. A variable-length list of facts joins with ' · ', lines with '\n'. Whitespace padding around one t( call is layout and allowed.
- UI-visible English never sits outside the catalog, packages included (status hints, api-core parse errors): tables hold message keys and t( runs at call time.
- An icon-button tooltip and aria-label share one key (.tooltip), phrased as the action label with no shortcut text; the chord chip follows the label inside the tooltip (`shortcut` prop), and the button gets `aria-keyshortcuts`.
- Confirm dialogs: title is '<Verb> <object>?'; body names the instance in “ ” and states the consequence; irreversible actions add common.confirm.irreversible; buttons are Cancel plus the title’s verb.
- Empty states read 'No <items> yet' when the user can create one, else 'No <items>'; filtered-empty is 'No matches'.
- Error copy: action failed is 'Couldn’t <verb> <object>.' or with ': {error}'; a blocked precondition is 'Can’t <verb>: <reason>.'; a QueryState load failure is 'Couldn’t load' plus a Retry action.
- Status words are short sentence-case phrases; raw engine states (Docker running, plan node names) are data and shown as is.

| Concept | Use | Not |
|---|---|---|
| Destroy a stored item | `Delete` | |
| Detach, item survives | `Remove` | |
| Empty a list or field | `Clear` | |
| Abandon a dialog | `Cancel` (also confirm cancel) | `Keep`, `Leave it` |
| End a transient surface | `Close` | |
| Toggle a persistent part | `Show <x>` / `Hide <x>` | |
| Remove a notice | `Dismiss` | |
| Drop unsaved changes | `Discard` / `Discard changes` | `Revert` (git word) |
| Settings to default | `Reset to default` | |
| Persist | `Save` | |
| Apply pending, stay open | `Apply` | `Confirm`, `OK` |
| New thing (menu, toolbar) | `New <thing>…` | |
| Creation dialog primary | `Create` | |
| Append in an editor or list | `Add <thing>` (no `+` prefix) | |
| Import | `Import <thing>…` | |
| Re-fetch | `Refresh` | `Reload` |
| Re-attempt | `Retry` | `Try again` |
| Execute once | `Run` | |
| Long-running process | `Start` / `Stop` | |
| Undo an in-progress git operation | `Abort` | |
| Take over an agent run | `Take over` | |
| Choose in a picker | `Choose` | `Pick` |
| Select in a list | `Select` | |
| Edit | `Edit` (`Edit credentials…`) | `Update` (reserved for app update) |
| Settings | `Settings`, `Open settings` | `Preferences` |
| Copy | `Copy <thing>`, `Copy as <format>`, `Copy for agent` | |
| Copy feedback | whole messages (`Copied name`), `Couldn’t copy: {error}` | noun fragments |
| Git checkout | `Check out` (verb), `checkout` (noun) | `Checkout` as a verb |
| Loading | `Loading…`, `Loading <noun>…` | |
| Empty | `No <items> yet`, `No <items>`, `No matches` | `Nothing to show` |
| Load or action failure | `Couldn’t <verb> <object>: {error}` | `Failed to`, `Could not` |
| Precondition | `Can’t <verb>: <reason>.` | |
| Irreversible | `This can’t be undone.` | |
| Show more / load more | `Show more` (reveal capped items), `Load more` (fetch next page) | |
| Terms | `repository` (not `repo`), `folder` (not `directory`, except `working directory`), `ID`, `for example` | |

- The catalog checker scripts/copy/check-catalog.ts (rules in catalogRules.ts) runs under bun run lint and enforces rules C1-C11 on the i18n catalog.
- Catalog rule C10 flags unused keys (--unused, on in lint) and scans internal/ Go callers for backend.* keys.
- Catalog rule C6 requires sentence case (title case under backend.menu.*); C8 covers plural shape and allows only named placeholders in backend.* messages.
- Catalog duplicate-text exemptions live in ALLOWED_DUPLICATES, which is empty; each entry needs a reason.
- The source guard scripts/copy/check-copy.ts (Babel and @vue/compiler-sfc ASTs) runs under bun run lint and enforces U64-U71, U182 and U208: no template text, static text attributes, string literals in template expressions, strings in text properties or announce calls, vue-i18n use outside the i18n folder, concatenated or composed translations (template literals, `+`, joins outside ' · ' and '\n'), prose literals outside the catalog (U208), t( at module scope, and t params differing from message placeholders; U182 (ownership.ts) flags a catalog key read outside its module's namespace, except common, format, shared, theme, backend and the named pairs in exemptions.ts.
- Source-guard exemptions are in scripts/copy/exemptions.ts, one rule for one file with a reason; a stale exemption with no hit left fails. They cover only font names, protocol tokens, command syntax, EJSON syntax, CLI flag names, Go-mirrored run notes, agent prompt text.
- bun scripts/copy/check-copy.ts --all prints every source-guard hit.
- The Go reader packages/theme/src/i18n/catalog.go embeds en.json; i18n.T replaces {name} placeholders (given a map such as map[string]string{"appName": name}) and panics on an unknown key.
- backend.* keys hold native menu text, OS notification and prompt titles, native dialog titles, definition section titles and query plan roots; named placeholders only, no plural.
- Go call sites of i18n.T must pass a literal key and nil or a map literal, because catalog_test.go checks key existence and placeholders for every i18n.T( in the repo.
- Menu text duplicates common.* wording by design, because Go reads backend.* only.
- Add new strings to en.json under the owning module's namespace (common.* if shared), keeping it sorted; biome check --write sorts and formats. Use t('…') in script or template, or CatalogText around elements.
- Specs keep literal expected strings, because the wording is the contract.
- To add a locale, copy en.json to <locale>.json keeping keys, placeholders and plural branches, register it in packages/theme/src/i18n/index.ts messages, add it to CopyLocale, and add a switch in settings.
- Monaco, SlickGrid and xterm need their own locale packs when adding a locale.

- GPUI app: `kira-i18n` reads the same `en.json`. `build.rs` writes one constant per key, `catalog::<top key>::<REST_OF_KEY>` (camelCase to SNAKE_CASE; two keys with one name fail the build), so a missing key is a compile error; N29 refuses a hand-made `Message` elsewhere. `Translator::t` takes named `Arg`s: a `Count` is grouped in the locale and `count` picks the branch, as on the web. A parameter missing at a call panics in debug builds and shows `{name}` in release. `check-catalog.ts --unused` counts `module::NAME` uses in `.rs` files.
- GPUI formats: `kira-i18n::format` ports `format.ts` and `number.ts` with `now` and the zone as arguments. `testdata/format-cases.json` (written by `crates/kira-i18n/scripts/format-cases.ts` under Bun, `en-US` and `de-DE`, zones UTC and Europe/Berlin) is read by the crate's tests and by `format.spec.ts`. It holds macOS ICU's answers; `format-cases.linux.json` holds only the cases Linux ICU answers differently, applied over it by `format.spec.ts` on Linux. Run the script on macOS after changing the case list, then on Linux. Known ICU differences, ignored by the comparison on punctuation only: `formatDateTime` (Bun joins date and time with ` at ` and a plain space before AM/PM, ICU4X with `, ` and U+202F), `formatWeekdayDate` and `formatZonedWeekdayClock` (comma and period around the weekday). `formatCurrency` knows the dollar's place only as prefix (`$0.42`) or, for `de` and the languages that follow its pattern, suffix (`0,42 $`); the symbol itself is always `$`.

### Consistency conventions (P266)

- Consistency conventions are enforced by guards: scripts/check-ui-primitives.sh (U72-U82), scripts/check-conventions.ts (N1-N23), internal/conventiontest (G1-G3, G5-G8), Biome noConsole, golangci sloglint.
- Each convention guard keeps a named exemption list with a reason per entry; an entry that exempts nothing fails, so the lists only shrink.
- The UI uses one glyph set: codicons, referenced by bare names (e.g. trash, not codicon-trash).
- Use simple-icons for third-party brand marks and seti for file types.
- @lucide/vue is allowed only inside vendored packages/theme/src/components/ui/** (guard U72).
- The concept-to-icon table is ICON in packages/theme/src/icons.ts; a concept uses its row everywhere, and a kind of thing (file, engine) uses its kind icon.
- Icon names gear, settings, kebab-vertical and pencil are banned.
- No 'codicon-…' string literals are allowed outside CodiconIcon.vue, Spinner.vue, and the theme package (guard U73).

| Concept | Icon |
|---|---|
| Delete (destroys stored data) | `trash` |
| Remove from a list, row or selection; close; clear field | `close` |
| Remove a draft row from a form list before save | `close` (`ICON.remove`); `trash` only when the click destroys stored data |
| Take an item out of a list (even when confirmed) | `close` (`ICON.remove`); `ICON.delete` only when data is destroyed |
| Cancel a running operation | `debug-stop` (`ICON.stop`) |
| Clear all | `clear-all` |
| Add | `add` |
| Copy / duplicate | `copy` / `files` |
| Edit, rename | `edit` |
| Refresh, search, filter, history | `refresh`, `search`, `filter`, `history` |
| Run, stop, restart | `play`, `debug-stop`, `debug-restart` |
| Resume a paused or stopped run | `debug-continue` (`ICON.resume`) |
| Take over a run in a terminal | `terminal` (`ICON.takeOver`) |
| Open in a new tab | `empty-window` (`ICON.openInNewTab`) |
| Reset to default, revert, discard | `discard` |
| Settings | `settings-gear` |
| More actions | `ellipsis` |
| Back to previous view | `arrow-left` |
| Step within a sequence (page, month) | `chevron-left`, `chevron-right` |
| New collection or folder | `new-folder` |
| Environments, variables | `server-environment`, `variable-group` |
| Error, warning, info, success | `error`, `warning`, `info`, `check` |

- IPC errors use the wire shape ipcerr.Error{code, message, details?}.
- The error code registry lives in Go at internal/ipcerr/codes.go (typed Code) and in TS at packages/shared/domain/errorCodes.ts (ERROR_CODES, CLIENT_ERROR_CODES raised only in TS, isRetryable); check-conventions N6 fails when the two differ.
- Generic error codes are E_INTERNAL, E_CONTRACT, E_BAD_REQUEST, E_NOT_FOUND, E_CONFLICT, E_UNAVAILABLE, E_TIMEOUT, E_CANCELLED, E_TRANSPORT, E_UNAUTHORIZED, E_FORBIDDEN, E_READ_ONLY, E_TOO_LARGE, E_UNSUPPORTED, E_RATE_LIMITED, E_DISCONNECTED, E_SECRET_STORE.
- Add a domain error code (e.g. E_CONNECT, E_AUTH, E_QUERY, E_ENGINE_DOWN, E_GIT_*, E_PREPARING) only where a UI branches on it.
- OS errno strings such as ESRCH are not error codes.
- E_BAD_REQUEST means user input was refused, including over-long ADE message, yaml and script inputs (backend.space.ade.messageTooLong, scriptTooLarge, yamlTooLarge).
- E_CONFLICT means a state precondition failed, such as a stale baseHash. The client tests it with `isConflict`.
- E_CONTRACT means a caller bug (the UI always sets the value).
- User-visible error messages are catalog text via ipcerr.T(code, key, params) (adapters.T for adapters); raw text from outside Kira (driver, server, git, OS) stays verbatim.
- ipcerr.Contract(format, args…) and ipcerr.Required(field) produce E_CONTRACT with English developer text.
- Message catalog keys use the prefixes backend.studio.*, backend.space.*, backend.core.*, backend.error.*; Go sends non-error text (preview blockers, run notes) the same way.
- Convention check G1 flags a literal message, and G2 flags an "E_…" literal outside codes.go.
- errorText(err) in bridge/codedError.ts shows the error message; E_CONTRACT wraps it in common.error.contract.body.
- Retry is shown only when isRetryable(code); never for E_NOT_FOUND, E_CONTRACT, E_BAD_REQUEST, E_FORBIDDEN, E_UNAUTHORIZED, E_UNSUPPORTED, E_READ_ONLY, E_TOO_LARGE, E_CONFLICT.

| Situation | Surface |
|---|---|
| Load | `QueryState` (pane or inline), in place |
| Dialog action, field-specific | `FieldError` under the field |
| Dialog action, other | `Alert variant error` at top of `DialogBody`; dialog stays open |
| Row or tree action | Row error popover, or the module strip `Alert` |
| Copy or open-link failure | Live-region announcement (`common.error.openLink.announce`) |
| Background call nobody waits on | `fireAndForget(promise, scope)`: logs, no UI |

- In the UI, use bridge/log.ts logWarn/logError instead of console.* (enforced by Biome noConsole).
- Never use bare void control.x() calls (U77) or empty .catch(() => {}) handlers (U81).
- Open links through createOpenExternal (bridge/openExternal.ts, U79).
- Go slog calls must carry a "scope" attribute (G3) and log errors under the "err" key.
- Decode errors in packages/shared/protocol/frame.ts stay thrown Errors because they are internal invariants, shown only as E_INTERNAL detail.
- Bridge API method verbs: List, Get, Create, Update (patch), Save (create or replace from a client draft), Upsert, Set (one value or whole document), Delete (destroys a stored record), Remove (detaches, record survives), Cancel<Thing>, Stop.
- Each bridge method takes one <Service><Method>Args struct or none, and list methods return [] never null.
- Bridge events are named kira:<domain>:<event> with both segments camelCase (N5); gitrpc repo.changed dot names and in-process op:start/op:end are separate namespaces.
- Streaming APIs use a start method, events keyed by id, and a stop method.
- Pagination uses PagePosition plus hasMore; bounded lists use limit plus truncated.
- baseHash is the hash of what the client edited and conflicts are refused with E_CONFLICT; hash identifies a confirmed preview. They are two concepts with two names.

| State | Home |
|---|---|
| User preference | Settings (Go DB leaves, `SettingsService`) |
| App-wide panel geometry | Layout store (Go DB) |
| Per-tab view state | Tab `state_json` |
| Per-device convenience | `usePersistedState`, key `kira.<module>.<name>` |
| Git view state | `ViewStateStore` |
| Files under KIRA_SPACE_HOME | Atomic write (`internal/fileservice`) |
| LLM prompt overrides | `<home>/config/prompts/llm-prompts.json` (`internal/fileservice`), see "App prompts" |

- Settings sections and leaves are camelCase and new booleans are positive; api.disableCookieJar keeps its name because renaming it rewrites user data.
- Inside the Settings dialog every leaf is draft plus Save; a control outside the dialog applies at once through patchSettings.
- SettingsShell orders panes with Appearance first; Advanced, then About last.
- Settings field anatomy is a label row with reset button, the control, FieldError, then description; booleans are Switch.
- Shared settings fields live in packages/workbench/src/settings/fields/ (e.g. FontFamilyField used in both Appearance panes); rowColoring is Studio-only.
- Adding a setting requires: Go model, default and validation; leaf upsert; zod schema and default in state/settingsDomain.ts; pane field; catalog keys; reset button; flow test.
- Motion and touch tokens --kira-motion (150ms), --kira-ease and --kira-touch-target (44px; h-touch, size-touch, min-h-touch) are defined in tokens.css.
- App code must not set duration-*, ease-* or animate-in/out classes (U75).
- prefers-reduced-motion: reduce zeroes transitions and animations in base.css, except Spinner.
- Native scrollbars (base.css, pointer: fine only) keep a 12px classic gutter; the thumb is transparent until the pointer is inside that scroller. Thumb colour rides --kira-scrollbar-thumb, set by :where(:hover) on the scroller and reset on every element, because WebKit never repaints a :hover::-webkit-scrollbar-thumb rule and scrollbar-color/scrollbar-width drop the custom styling. Thumb :active keeps a dragged bar shown. Monaco and xterm keep their own hover-reveal scrollbars.
- QueryState shows its default loading state after TIMING.spinnerDelay (300ms), while Button pending shows its spinner at once.
- The drag ghost class is SORTABLE_GHOST_CLASS (U76). No list sets a chosen class: Sortable's unstyled default keeps a press from flashing a ring.
- Mobile code never hard-codes h-11 (U82).
- EmptyState (theme) is the only Empty composition (U74), with props/slots icon?, title, description?, default slot for actions, and media slot only for a content illustration; `loading` swaps the icon for a Spinner. Every EmptyState has icon or loading (U131); media never holds a CodiconIcon or Spinner (U127).
- A side panel empty state gets icon, title and a one-line description with no button (U78); its action lives on the module front door.
- ModuleStart (workbench) is the module front door: icon, title, description, one primary action, optional secondary actions and #below; error or unavailable states may carry Retry.
- The command palette (CommandPalette.vue, palette.ts in packages/workbench/src/shortcuts/) is shared; the app supplies commands with providePaletteCommands. A command that moves focus sets `movesFocus` and runs on the dialog's close-auto-focus, so the focus restore cannot undo it.
- The palette lists only commands with no other entry point: no visible button, menu-bar item or chord (a right-click menu or an empty-start button does not count). Today that is the three API ones (`api.variables`, `api.dynamicValues`, `api.importCurl`), listed in API mode of the main window only; every other mode shows the empty state. Every other action has a chord in `SHORTCUTS`.
- Module actions (`app.new` ⌘N, `app.newAlternate` ⌥⌘N, `app.import` ⌘O, `app.environments` ⌥⌘E, every module) are Go menu accelerators, one channel each. `moduleActions.ts` (`MODULE_ACTIONS`) dispatches by active module to that module's own "+" or import control; a module or action without an entry does nothing, and the opened-files and other non-main windows ignore them. Automations hands its create flow a request through `useNewScriptRequestStore`, since its panel is `v-if`'d on the project panel. Each module's control shows its chord through `moduleShortcut(mode, action)` over `MODULE_SHORTCUTS` (packages/shared/domain/moduleShortcuts.ts); `MODULE_ACTIONS` is typed from that table, so a mapped pair without a handler, or the reverse, fails typecheck.
- Guard N19 (`scripts/check-conventions.ts`) fails when a registry chord that the app binds has no display site (`shortcut=`, `shortcut:`, `moduleShortcut`, `<ShortcutKbd>`, Go `Shortcuts[..].Accelerator()`), or a display names an unmapped binding; `SHORTCUT_NO_CONTROL` and `SHORTCUT_SHOWN_ELSEWHERE` list the deliberate gaps. `TestBuildTemplateShowsEveryGlobalChord` (internal/appshell) asserts every global chord carries its accelerator in the native menu. Dialog header X shows ⎋ (form) or ⇧⎋ (prompt); dialog commit buttons keep their inline chip.
- Guard N20 (`scripts/check-conventions.ts`) fails on a `<style>` block in a `.vue`/`.astro` file without a leading `Kept CSS: <reason>` comment, a static `style="..."` attribute in a template, and a tracked `.css` outside `docs/` that is not in `CSS_FILES_OK`. Bound `:style` stays allowed for runtime values.
- Guard N21 (`scripts/check-conventions.ts`) fails on a phase id (`P<n>`), a plan section mark (`§` outside a `*.md §` ref), a plan iteration (`iter<n>`), a plan decision id pair (`G24 D15`), a review or decision id (`I2-28`, `T2-5`, `OQ-3`) or a `docs/v<ch>/`/`plans/P<n>` pointer in a comment line of tracked Go, TS, Vue, CSS, Astro, shell, YAML and SQL sources. A comment says why; history lives in git and `docs/history/`. A comment that must name one (a percentile such as `P99`) carries `conventions-allow N21: reason`.
- Guard N22 (`scripts/check-conventions.ts`) fails on a comment that ends mid-sentence or holds an unmatched bracket. A code literal with an odd bracket goes in backticks. `conventions-allow N22: reason` on the block's first line or the line before skips it.
- Guard N23 (`scripts/check-conventions.ts`) fails on a comment-only line over 100 columns (tab width 4). URL, single-token and directive lines are exempt; `conventions-allow N23: reason` on the line or the line before skips it.
- Linux dev only: the Ctrl+N/O/E/U menu accelerators steal readline keys from the terminal, and Ctrl+Shift+U is IBus Unicode entry on GNOME. macOS is the only target.
- Both app menus carry View: Command palette and Find. Find opens the focused left panel's search, else the active view's find.
- WorkbenchTitleBar is the one title bar; LogLines is the one virtualized log viewer; its text selects (`select-text`, body is `select-none`), and a whole-log copy goes through CopyLogButton over the loaded chunks, since unmounted virtual rows drop out of a drag selection; StatusBar stays in the app.
- Text a person reads as data opts back into selection with `select-text` (LogLines, CodeBlock, run outcome text, op log, console result cells). A tab view's root fills MainView with `h-full`: MainView's host is not a flex column, so `flex-1` alone takes content height.
- Shared UI test helpers live in packages/workbench/src/testing/ui/; app-only ones in apps/*/tests/ui/support/.
- Persistence ids are TEXT UUID (v7 for new keys; legacy v4 rows stay valid, `ids.IsUUID` accepts any version). See "Ids".
- New timestamp columns are INTEGER unix ms named *_at; older TEXT ISO columns stay as legacy, and N7 refuses new ones.
- Migrations are named NNNN_<phase>_<slug>.sql.
- File access goes through `internal/fileservice`; G8 bans direct `os` file calls, `filepath` walks and globs, `io/ioutil`, `renameio` and `internal/fswatch` imports outside a reasoned allowlist (see File service (P700)). G4 is retired.
- G5: no CLI credential access under githost/, internal/cliprobe, internal/docker, internal/harness/claude, internal/harness/opencode, internal/agentport and configsync (see `docs/architecture/cli-credentials.md`).
- File naming: .vue files PascalCase; .ts files camelCase with role suffixes .worker, .check; colocated tests are <module>.spec.ts, never .test.ts (N1, N2).
- Name helper folders lib/, never util, utils or helpers (N3).
- Stores live in state/ and workbench composables in behaviour/; a Pinia id is the export name without use/create and Store, camelCase (N4).
- Short SHA is 7 characters (shortSha, Go gitclient.ShortSHA, U82); Docker ids stay 12.
- A list that grows with user data and can pass 200 rows must use useVirtualRows, VirtualList (packages/workbench/src/components/VirtualList.vue) or SlickGrid; plain v-for only when bounded to 200 or fewer by construction. A flat keyboard listbox uses VirtualList; direct useVirtualRows plus useListNavigation needs a PERMANENT reason (U164).
- A picker section showing a large set caps with useCappedList plus ShowMoreButton (U80).
- Performance budgets: keystroke p50 50ms, scroll p95 80ms, tab switch gate 300ms.

### UI leftover conventions (P267)

- Use text-muted-foreground for row meta, KV keys, secondary labels and values, timestamps, counts, icons, DialogDescription and bar status; muted never uses opacity.
- Use text-subtle for section headings and legends, FieldDescription, empty and inline-state lines, placeholders, NULL markers and row numbers.
- Use cursor-default on every control and row; pointer only for Button variant="link", linkify.ts anchors and the PR badge link; grab on drag handles; never help or copy cursors.
- View or detail titles use DetailHeader (text-kira-lg font-medium); sections use SectionHeading (pane, panel, list, picker) or FieldSet + FieldLegend + FieldDescription (form, settings pane).
- A hint paragraph is FieldDescription; an empty line is InlineState kind="empty" or EmptyState.
- Identifiers (ids, shas, branches, refs, paths) use font-data and are shown through Identifier (short, copyable, split="path"); single-line overflow uses TruncatedText.
- Multi-line overflow uses ClampedContent (first lines, fade, Show more / Show less; no link when content fits).
- Show counts in a tab, section or row as plain rowMeta; use Badge count only for attention; never put "(n)" in label text.
- Button ghost variant is used only for the DialogHeader close; text actions use the link variant.
- Disclosure (built on reka Collapsible) replaces <details>.
- Loading placeholders wait SPINNER_DELAY (packages/theme/src/timing.ts, TIMING.spinnerDelay) before showing.
- CodiconIcon size must be one of 12, 13, 16, 24; RunState is a Spinner at size 12 or a StatusDot error.
- .kira-prose in base.css is the one prose layer.
- Elevation tiers: Popover z-(--kira-z-popover) + shadow-kira; Dialog, overlay, CommandDialog z-(--kira-z-dialog) + shadow-kira; DropdownMenu z-(--kira-z-menu) + shadow-kira; Tooltip z-(--kira-z-tooltip) with no shadow; in-pane layers z-1..3.
- TooltipContent has two variants sharing one ground (elevated, ring, shadow, no arrow, sideOffset 4, fade only): `default` (padded, max-w-sm, plain text, `\n` breaks lines) and `surface` (layout only, caller pads) for rich content using the ADE tones, which are dark-only. A branch chip inside a default tooltip renders neutral via `data-chip="branch"`.
- Density scale is 0.5, 1, 1.5, 2, 3, 4; 0.25/1.25/1.75/2.5/3.5 are not allowed anywhere. Dialog width uses size variants only.
- With DialogContent dirty, outside click is ignored, and Esc and the header X ask the discard confirm. No footer Cancel or Close: the X is the dismiss (U212).
- Every host (Studio, Space, Space mobile, git-ui mount()) calls provideShellServices(app, queryClient) from bootstrapShell.ts once per createApp (git-ui main.ts and each Monaco view-zone app in reviewDecorations.ts included), providing CONFIRM_DISCARD_KEY backed by the confirm store, because theme cannot import the store, and installing VueQueryPlugin with that client so useAsyncAction works in every host.
- Each host mounts one ConfirmDialog; mobile passes touch for 44px buttons. Tabs ask before closing a dirty tab (TabKindDef.isDirty). A kind with `confirmClose` asks its own question instead; the confirm store's `choose()` adds a secondary button (Discard beside Save; the X is Cancel), and one button stays emphasised.
- Two button looks: toolbar (borderless) and outline (1px border, transparent, hover:bg-field). No filled button. Emphasis is the border: dialog-primary is the accent outline with text-fg, dialog-danger is the error outline. The ADE task step action (AdeTaskActionButton) alone adds the Button `outline` tone (agent, green, amber, red, purple) to `dialog`: border, text or glyph and focus outline in the tone, no fill, bound from `TaskAction.tone` (U210, U211); the plan card icon is `toolbar` with the tone on the glyph only, no border.
- A labelled destructive commit (footer, confirm strip) is dialog-danger; an in-view, icon or toolbar one is toolbar plus data-tone="error". Toggle state goes through aria-pressed (TooltipIconButton pressed) or aria-expanded, never a bg-field class.
- Fills stay only on state controls (Checkbox, Radio, Switch, Progress), selection (bg-select, date cells) and indicators (StatusDot, Badge, ADE SOLID_CLASS). Solid fill on a button fails U106.
- DialogHeader has no icon (U107), and a dialog footer has one emphasised button. Dialog, command palette and text prompt share dialogSurface (`bg-dialog`, darker than `bg`, over scrim 0.6); popover, menus and toasts share floatingSurface (`bg-elevated`). Both in packages/theme/src/lib/frames.ts. DialogHeader stacks title and DialogDescription; extras (badges, subject) live in the description, buttons in footer #start.
- Toasts and corner prompt chips share one top-right column (packages/workbench CornerStack): chips (ApprovalsToast, ConfigSyncToast) first, Sonner toasts below, 8px under the title bar, 16px from the right edge; the toast offset follows the chips' measured height.
- Sonner toasts carry errors only (U213, P698): no loading, success or info toast. An ADE op's progress is its chip (AdeOpStatus) on the task or session, or a pending button; its result is the board push and its Operations panel row. A failed client op toasts its error (toast id = op id) and, with a task, also sets that task's action error; a backend agent op toasts its error only past TIMING.slowOp. Corner chips (ApprovalsToast, PromptsToast, ConfigSyncToast) are actionable waits, not results.
- Operation failures use Alert variant="error" in the body; FieldError is only under a field or as a one-line footer status, paired with aria-invalid and aria-describedby (useFormErrors).
- Use Button pending for busy state, never :disabled on a busy flag.
- packages/theme/src/format.ts owns formatBytes (1024 base, KB/MB/GB, space before unit), formatPercent, formatDuration (0.42ms, 240ms, 3.4s, no space), formatCompactDuration, formatCurrency, formatElapsed, formatZonedWeekdayClock and displayValue; formatCount lives in i18n/number.ts. A countdown or running clock is formatElapsed; a displayed percentage is formatPercent.
- formatCompactDuration uses ceil for TTLs and steps seconds, minutes, hours, then days at 24h (e.g. 2d 3h).
- Relative time has one vocabulary, `relativeTimeOptions()` in packages/theme/src/format.ts (floor; m, h, d, mo, y; past "ago", future "in"); formatRelative and useRelativeTime both read it. A standalone instant in a template is `RelativeTime` (packages/workbench, ticks, absolute tooltip); formatRelative and `useRelativeTime` only inside composed text (U163, U173).
- packages/workbench/src/behaviour/format.ts re-exports the theme formatters and keeps the reactive useRelativeTime; t() formats numeric params with formatCount while plural still keys on count.
- Right-click selects (or focuses) before opening the context menu, through nav.contextMenu.
- Every useSortableReorder caller outside the left panel passes keyboard: true; left-panel lists reorder by drag only. Explicit-Save surfaces bind form.save.
- Every debounce, poll, tick and UI delay must be a TIMING key, and sort comparators must end on a stable key.
- Bind shortcuts printed on a surface there; trees use useTreeShortcuts; refresh is F5 only; the file tree is virtual (useTreeVirtualRows) and caps at 500 via useCappedList only inside an expanded commit row (`capped`).
- In-memory trees (Studio collections) persist expanded keys with usePersistedState('kira.<module>.expanded', []); lazy IPC trees (Studio project tree, Space task Files tree) do not restore.
- UI convention guards are wired into bun run lint: scripts/check-ui-primitives.sh (U83-U207) and scripts/check-conventions.ts (N8-N12), plus check-theme-classes.sh which bans stock shadow-(sm|md|lg|xl|2xl).
- check-conventions.ts N8-N12 check duplicate spec helpers, .ts files under components/, .vue files over 600 lines, printed shortcuts without binding, and state/ dir and menu file naming.
- check-ui-primitives.sh keeps 55 named PERMANENT lines, each with a reason; its built-in exempt column fails when an entry exempts nothing (suffix ! opts a blanket directory out).
- vue-tsc checkUnknownComponents, inside typecheck, catches unresolved components.

### Shared pickers (P398)

- One ProjectPicker and one BranchPicker, in packages/workbench/src/components/pickers/, serve every project or branch choice in Studio, Space and git-ui. Callers feed PickerOption[]; no caller builds its own list, combobox or select.
- Both wrap PickerPopover (trigger, Popover, inline mode) over PickerCombobox (shadcn-vue Command with ignoreFilter). rankOptions in lib/optionRank.ts filters, ranks, groups and orders; useCappedList plus ShowMoreButton cap a section at 50.
- Ranking (P871): an empty query leads with the `current` option, then up to 5 recents (`usePickerRecentsStore`, keyed by the caller's `recentKey`, unknown and disabled ones skipped), then the listing order. A query ranks label hits with @leeoniya/ufuzzy (`intraMode: 1`: one typo and out-of-order terms, no subsequence match), an exact label first, then detail, subtitle and keyword hits; groups dissolve into one ranked list. Matches show as `mark` through HighlightedText.
- Every picker input and dialog sets `data-dialog-initial` on its focus target (PopoverContent and DialogContent read it), and Esc clears a non-empty query before it closes. Shared states: a first load is an InlineState loading row, `refreshing` a spinner over kept rows, `error` an InlineState error row (never an empty list), a query with no match `common.picker.noMatch.empty`.
- A search field that also accepts a pasted link reads it with the backend (`ReadLinkText`), never a frontend URL regex. CommandPalette reuses the same ranking through CommandDialog `ignore-filter`.
- Test ids derive from the caller's testid: the trigger is testid, then testid-search, testid-option-<id>, testid-custom, testid-error, testid-more, testid-content. A PickerOption.testid overrides the option id.
- Reka single-select toggles on reselect, so pickers act on the select event, never on the model change.
- BranchPicker create offers "Create branch <name>" for a validated new name; custom offers "Use <value>" for any ref or sha. ProjectPicker custom offers free entry for keys outside the list.
- A disabled option shows its reason inline, never hover-only.
- ADE base exclusions ship as codes (self, stacked) in adewire.BasePick.Excluded; the frontend owns the text. Candidate branches load per repo (adeTaskCandidateBranches takes codeRepoId).
- git-ui option builders live in lib/refOptions.ts. Suggested base options use the s: value prefix so the same ref in the branch list keeps a unique value.
- The git-ui toolbar popover (tabs for branches, tags, stashes, worktrees, stacks) is RefsPopover.vue, separate from the shared picker.

### UI uniformity rules (P672, P674)

- Dialog size by content: sm confirm or single field; md form up to about 8 fields; lg sections or list picker; xl two panes, diff, preview; 2xl fixed-height editor or multi-tab config; full review windows only.
- Dialog footer: `#start` secondary actions, then alternate, one emphasised button (dialog-primary, dialog-danger or dialog-approve) rightmost. Header is the title plus an optional DialogDescription for intro text; mode tabs open DialogBody. Body keeps dialogBodyClass (only `flush`, `min-h-*`); sections are FieldSet + FieldLegend or SectionHeading. Failure is an error Alert as last body child, field validation FieldError. No footer button only dismisses: the header X does (U212); a dismiss button stays only where the X is hidden or the button sends its own answer (Deny, Dismiss a restore offer, Not now that declines), and is `dialog`. `#start` text inherits `text-kira-sm text-subtle` (bare span); queue counts go there. Destructive confirm: `DialogContent destructive`, the header X carries `data-dialog-dismiss`. `flush` body never re-adds padding; tab panes inside a body carry none.
- Button size by host: form commit kira-lg; bars, rows, popover action rows kira or TooltipIconButton; link is inline. Outline (dialog*) only commits a form or answers a question; every other in-view action is toolbar with a leading icon. The task step action is the one in-view outline: `dialog` plus `:outline="action.tone"`, labelled in the task panel header and the workflow block's current step (U210); no other Button takes `outline` (U211). A shortcut hint on a Button is its `shortcut` prop (a `ShortcutId`). Form save bars are SaveBar (packages/workbench): discard outline, save primary. A select-like trigger ends with chevron-down.
- One field label: FieldLabel (bare Label only sr-only, or with placement-only classes for a checkbox or switch in a bar, menu or list row). Two layouts: stacked Field, or `Field orientation="responsive"` (label column 7.5rem once the nearest `@container` is 24rem wide, stacked below; the host pane carries `@container`). Checkbox and switch rows are `Field orientation="horizontal"`, control first, then FieldContent (FieldLabel, FieldDescription), reset button `ml-auto`; Checkbox classes place it only: no size, colour, fill or shape class and no icon child (U110), and shows the primitive minus glyph when indeterminate. FieldSet without gap override. Fixed widths w-24, w-40, w-56 only. Textarea steps: short text the primitive default (`font-data` for data), prompt or body `min-h-24 max-h-90 resize-y`, code or script `min-h-32 max-h-90 resize-y font-data`; no `rows`. Form controls take the primitive default size; `size="kira"` only in bars and rows, and a form control in a ViewToolbar, PanelHeader or PopoverBar always takes it (U161). A required field marks its FieldLabel `required` (U160), never a hand asterisk. Every control has a name: FieldLabel `for` its id, or aria-label in bars, rows and cells (U133). A colour choice is SwatchPicker. FieldLegend is the first child of its FieldSet; legend actions go in its `#actions` slot. FieldDescription follows the control.
- Menus render MenuItems from a MenuItem[] (`testId` keeps a host testid; disabled reason is `hint`); kinds are item, submenu, radio, checkbox (`keepOpen` for toggles that stay open), separator, label; a hand entry only for option content a kind cannot carry (AdeChip, per-method colour, rich label block), with a comment. An option picker showing the current value is a radio kind (`value` null is the none option); the check indicator is the primitive codicon and never overridden (U141). Menu icons 13 and muted (U116 fails a toned icon in a hand entry); a danger item's icon follows its error colour. Popovers have two shapes: default (form: fields and a right-aligned action row, optional PopoverHeader) and `flush` (list: SectionHeading or PopoverHeader, PopoverBar for a search or tab bar, PopoverList for the row list, PopoverFooter px-1.5 py-1 holding a toolbar kira Button); a form block in a flush popover uses PopoverBody; no margin or padding class on a bar control (U145); widths w-56, w-80, w-96, w-120, w-auto only for a popover sized to one control.
- Rows come from rowVariants; trailing meta is rowMeta; entity lists are rows, tabular data SlickGrid or Table.
- Heading roles: PanelHeader (panel title bar, muted) is one grey step above SectionHeading (section in a panel, list or popover, subtle; actions in its default slot, right-aligned with case reset; `data` for a data-valued label; `#leading` icon or dot); FieldSet + FieldLegend groups a form; CardTitle on Card section titles a card (DetailSection); DetailHeader titles a view or detail pane (icon 16 muted or `#leading`, h2 lg 500 or `as="h1"` on a mobile screen, `#meta`, right-aligned `#actions`, `#description`, `#eyebrow`; `wrap` for long titles, `data` for a data name, `#control` for an inline-edit title). A view head (kind icon, title with dim prefix, badges, actions; the toolbar takes the band) is `ViewHead` (extra attrs bind to its toolbar). A window title bar title is TitleBarTitle (U146). A task window title bar (Files, Review, Proof) is `TaskWindowTitleBar`: kind icon, kind label and title, `#meta` facts, `#actions` of 22px title buttons (labelled first, destructive or toggle last). No other heading markup.
- Key-value data is KeyValueList: default density in panes, `density="compact"` (sm, row gap 0.5) in sidebars and tooltips; dt muted, dd fg, font-data per data value, no class for grid, gap or type. Rows align on baseline; `columns="fixed"` gives a 72px key column for aligned approval details.
- Card variants: inset (small block of text), section (titled group, DetailSection), list (scroll list of rows); classes only place the card in its parent; no bound :class; state shows through a Badge, never Card border, fill or opacity. Rows in a list sit in one list Card, never a box per row. CardHeader and CardTitle only through DetailSection; its content stacks with gap-2 (`flush`: none). Code text is CodeBlock; a row is never a Card. Card inset with an Input, Select or Checkbox is a Card section. U124 fails a Card class that sets padding, gap, type, fill, border, opacity or row layout, or a bound :class (AdeTaskCard is exempt: D1 board card tone, rail and selected fill).
- Status tones: running or in progress info (+ Spinner), succeeded ok, waiting or partial warn, failed error, idle or unknown neutral. Row or header uses Badge, dense list StatusDot, prose tone text. ADE pastel tones stay on the plan board and task cards (D1). The task step action's outline tone (theme `agent`, `status-*`, `error`) shows in every host of the action. Agent liveness `working` is ok; `unseen` and `waiting` info; `input` warn. `@theme/lib/statusTone` holds the map (`StatusTone`, `TONE_BADGE`, `TONE_TEXT`, `TONE_DOT`, `CHANGE_REQUEST_TONE`: open info, merged ok, draft and closed neutral; git-ui badges and ADE read it; `CHECK_TONE`/`checkTone`; `CHANGE_TONE`: added ok, changed warn, removed error, every diff and change-kind surface reads it). Off-board ADE renders a board `Tone` through `THEME_TONE`; an AdeChip with a tone is board-only (`:color` status chips go anywhere). U125 fails an ADE pastel map, tone token or toned AdeChip off the board. Unsaved marker is StatusDot warn. StatusDot `color` only for data colours (U151). `warn-text` and `note-text` are Alert-only (U147). Toolbar button tone through `tone` / `data-tone` (ok, warn, error, info), never a class (U149 also fails `TONE_TEXT[` or a quoted tone in a bound class); `toolbarTone` maps a StatusTone to it (neutral none). Badge `chip` only with its own colour class or style; untoned tags are the default Badge (U159), and a required tag is the default Badge; action icons stay muted (U150; the task step action's glyph takes its outline tone). Spinning icon is Spinner, never a CodiconIcon `spin` (U148). Connection icon colour `connIconClass` (fallback muted).
- State primitive by scope: whole pane EmptyState fill, list or section InlineState, failed operation with content kept Alert error, invalid field FieldError. FieldError never carries padding or stands in for a pane (U157). An empty list or section is InlineState, never FieldDescription (U158). Retry is a toolbar Button with `refresh`. EmptyState media only a content illustration. Skeleton shapes: text h-4, title h-control-lg w-1/3, block h-24 w-full. Failure: icon warning, title `common.state.loadFailed.title` or the view's failure key, error text as description, Retry toolbar. A block Skeleton may fill a fixed-height chart host.
- Plain hint: TextTooltip (`text` or `parts`; no tooltip when empty) or Tooltip; TextTooltip also takes `side`, `contentTestid` and `shortcut` (chip after the label); TooltipIconButton takes a shortcut only through `shortcut`, a `badge` slot and `contentTestid` (U144); a dead `:disabled="true"` Tooltip fails U142; TextTooltip around an icon-only Button fails U143; a plain-text Tooltip triple with only structural directives (`v-if`, `v-else-if`, `v-else`, `v-for`, `:key`), testid or side fails U123; a TextTooltip repeating a truncating child text is TruncatedText (U91); icon button TooltipIconButton; disabled reason TooltipDisabledTrigger; several facts TooltipDetails.
- Type roles: xl landing hero, lg detail and dialog titles, md body and controls (no class), sm meta, badges, section labels; font-data for data only, never font-mono. xl only ModuleStart and pairing codes (U128); `leading-normal` only on prose, `leading-none` on icon-aligned lines; case and tracking only in SectionHeading, PanelHeader and DetailSection (their action slots reset them) or masked data (U130).
- Spacing: bar px-1.5 gap-1; row from rowVariants gap-1.5; content pane p-3, blocks in a pane stack with gap-3, never margins, gap-2 inside; dialog body p-3 gap-3; card, popover, radio card keep the primitive 2.5 inset with gap-1.5 inside; inline icon and text gap-1, chips gap-1.5. Icons 13 in kira buttons, menus, rows, bars; 12 in Badge, chip, inline text and status or inline size buttons; 16 DetailHeader, card tile or title bar; 24 empty state. Steps 5 and up fail U88 except EmptyState inset and pairing hero; indent paddings stay.
- Radii: rounded-kira-sm controls, rows, chips, inset blocks; rounded-kira containers; rounded-full dots, avatars, count badges. Dividers 1px border-border; border-l-2 only for quotes; shadows only from elevation tiers. border-l-3 and border-2 only on the plan board and glyph outlines (U132); no arbitrary shadow (U129).
- Tabs by role: at most 5 short fixed options render SecondaryTabs: `choice` in a form (kira-lg) or in a row, cell or labelled strip (default size), `segmented` in a bar (ViewToolbar, PanelHeader, search bar). More than 5, a data-driven list, an action preset, or a set sharing a bar slot with a dependent select render NativeSelect (`size="kira"` in a bar or row, default in a form). A form value is SecondaryTabs `choice` (or RadioGroupCard for up to 6 options with descriptions); content sections `tabs`; view switch in a bar `segmented`. Bar-hosted controls stay `segmented`. Size: `choice` kira-lg beside form controls, default in a row or composer; `tabs` and `segmented` take no size (U126). A `choice` label is Field + FieldLabel with the same text as its aria-label. A view switch of the same content in a ViewToolbar is `segmented`. A text toggle is `Toggle` (default variant); an icon toggle is TooltipIconButton `:pressed`; a single pick from a list is SecondaryTabs or a `rowVariants` list, never pressed toolbar Buttons (U152). Toggle-shaped controls share idle muted text and `fg` when on (toggleVariants).
- Pane frame is `paneFrame`, standalone window body is `windowBody` (frames.ts); no hand copy (U155).
- Status glyphs are StatusDot or CodiconIcon, never text glyphs; arrows between values are `arrow-right` 12 (U156).
- Disclosure owns its content spacing; secondary disclosures pass `meta`; no trigger or content classes (U154). Tree depth indent is `rowIndent` (U153).
- Opacity never marks muted or state: tone, `rowVariants` muted/disabled, or `SORTABLE_GHOST_CLASS` (U90).
- Config secrets render `ConfigSecretsSection`: API, ADE and run file secrets alike; removing a stored secret is Delete.
- Log views take tail constants from `logTail.ts` and render lines through `LogLines`; toolbar order is follow, timestamps, wrap, tail (U165).
- A log view finds by filtering lines: `useLogFilter` (kept query, `SearchField`, matches marked, "N of M lines" status) and Copy log over the shown lines. `FindBar` is for documents and pages, not streams: a head-trimmed stream would move its cursor (U204).
- Config files: a save conflict is `SaveConflictAlert` (U166; optional `variant` error or warn), a form problem is `ConfigFormProblemAlert` (U167). A hash-guarded draft is `useGuardedDraft` (`behaviour/guardedDraft.ts`; a store that owns the value passes `state`) and a conflict check is `isConflict` (U205, U206). A config file dialog renders `ConfigFileDialog` (section tabs with error badges from pointers, `form` slot gets `{ section }`, one save error, Discard and Save footer, `QueryState` load; `SaveConflictAlert` has an optional `action` slot for non-conflict failures, such as the Switch to YAML link) (U207). Declined by design: `useFileEdit` (Monaco buffer, three-state conflict), `llmPromptDrafts` (batch under SettingsShell), `dockerEdit` (three-way rebase). Overwrite on a clean draft marks it dirty, then saves; a source push to a clean draft follows and does not reset the save error. Agent context and agent settings render `AdeAgentFilePane` (`ade/v2/agents/`), Save off while the draft is over `maxBytes`.
- Reset to default is `ResetToDefaultButton` (U168).
- `frames.ts` owns `dropIndicator` and `windowTabStrip` (U169, U170).
- A pending-work toast is `PendingToast`.
- An icon-only copy button is `CopyIconButton` (workbench): `ICON.copy`, `ICON.copied` for `TIMING.copiedFeedback`, error tone on failure (U171).
- A hidden secret value is `MaskedValue` (`MASKED_TEXT`: 8 bullets, subtle, wide tracking); composed text uses `MASKED_TEXT` (U172). U130's masked-data tracking exemption names `MaskedValue`.
- Marks render through `HighlightedText` (`markClass` for a non-search meaning) (U174).
- An approval-card meta link is Button `link-meta` (U175).
- A QueryState inline load failure shows Retry when retryable; `errorLabel` and `errorTestid` replace the text and testid; an `error` slot only for a host that draws the failure in its own frame (log views) (U176).
- An HTTP status is `HttpStatusBadge` (Studio): `statusClass` tone, `statusHint` tooltip, data font (U177).
- A docker section measured on demand is `MeasuredSection`: loading and not-measured as InlineState, first failure InlineState error, re-measure failure Alert error with data kept (U178).
- A byte size is `formatBytes` passed as `{size}`, never a raw count with "bytes". A binary body and a cut response body read the same in the HTTP pane and the approval card (U179).
- An approval-card kept name with its type is `KeptNameMark` (U180).
- JSON pretty-print, compact and is-JSON go through `beautify.ts` on `jsonc-parser` 3.3.1 (MIT): `visit` strict validation first (no comments, no trailing comma, no empty content; first error offset), then `format` whitespace edits applied in one pass (library `applyEdits` is quadratic) or scanner token slices joined for compact. Lossless; never `JSON.stringify(JSON.parse())` (U181).
- XML/HTML pretty-print, compact and is-XML go through `beautify.ts` on `htmlparser2` 12.0.0 (MIT; `entities` BSD-2-Clause), `Parser` with `xmlMode: true, decodeEntities: false`. Every node keeps its source slice (lossless). The parser never fails, so the walk refuses skipped input, text holding `<`, unterminated comment/CDATA/PI/DOCTYPE and implied closes, with keyed offsets. HTML void elements never open; boolean and unquoted attributes pass (HTTP Pretty view of HTML responses). Depth capped at 1000 (the parser's stack is quadratic in depth). The glue works around index quirks (close-tag and PI `endIndex`, DOCTYPE internal subset, stale `startIndex`); `beautify-lossless.spec.ts` guards them on upgrade.
- Catalog ownership: a module's sources use its own namespace plus `common`, `format`, `shared`, `theme`, `backend`; pairs mobile to `space.`, space to `git.`, `studio.proof.`; shell dirs (`src/workbench/`, `src/state/`, `src/shortcuts/`, `src/bridge/`, `App.vue`, `main.ts`) read `space` plus shared namespaces, pairs `studio.settings.`, `studio.mode.`, `studio.operations.`, `studio.tab.`, `llmPrompts.nav.`; `packages/workbench/src` reads `workbench`, `llmPrompts` its own (U182).
- Review request (P728): a held response payload repeats the prompt's request (`exec.response` `request`; `db.response` `params`, `placeholders`, `kept`). `ReviewRequest.vue` shows it in a collapsed first box (`<prefix>-box-request`) through `DbRequestView` and the exec request view, the same parts the prompt card uses. Scripted tabs read After (script output) and Before (raw result); `TestE2EReviewRequest*` pairs with `e2e-review-request.spec.ts`.
- A held result's "Will set" list is `StagedKeepList` (U183, P735: one `TempVarRow` line per value). Its x calls `KeptVarsService.DropStaged` (`ApprovalBroker.DropStaged`): the value leaves the held `Keep` views and the staged run, and the agent's `tempNotSet` lists it as "the user chose not to set it". The x on a stored temporary-variable row of a card calls `Clear`; a card waiting on that variable ends (P728, `TestE2EKeptDelete`).
- A transform script in an approval card with its kept marks, "may keep" line and reads note is `TransformScriptBlock` (U184).
- An exec approval card's command is `ExecFields` (U216, P778, P793, P795), never a bare `ApprovalCode` of argv. It is one `KeyValueList` grid, `columns="annotated"`, three columns: a key column (visible caption and icon slot, right-aligned), a command column sized to the widest value line, and a notes column (min 14rem) that every note of the card starts in, a 28px gutter right of the widest value. Lines are subgrids, so columns align across fields. The headline verb (its icon hangs in the key column on the row icons' centre), subject chips, every value, every pill and the raw command toggle start in the command column. A field row has one `dt` and one `dd`; a pill block (bool flags of one band: Scope, Effects, Runtime, Storage, Display, Options) has a visible band caption and an empty icon slot. Every row and pill block shows its caption; the headline has none. Each value, pill and mount sits on its own line (note-less pills pack on one line) and its note (`ExecNote`) sits in the notes column of that line: muted text, tone only on the glyph (`TONE_GLYPH` in `@theme/lib/statusTone`). Below the nearest `@container` width `@xl` (36rem) the note text hides and a popover trigger (`exec-approval-note-trigger`) takes its place, all triggers in one column right after the widest value (the `annotated` variant's `@max-xl` columns). A field past 6 values folds behind Show more. Glyphs live in `execGlyphs.ts`: the frontend owns codicon names, with a fallback by shape. `ExecValue` renders a value by `Field.Shape` (mount and port arrows, lock for read-only, KEY=VALUE pills, kube kind badges, method chip, `#` numbers). The raw command is `ExecRawCommand` in the `ExecFields` default slot: a `Raw command` link toggle in the Details toggle's look, then one line per `Token.Wrap`, ` \` continuations, hanging indent, a `CopyIconButton` copying `view.raw`; closed whenever a view exists. The outside-subset card shows the same lines open (`ExecRawLines`, copy writes `payload.raw`), a view-less raw stays open; with notes its lines grid into a command column and one notes column (`annotated` widths), without notes the lines keep the full width. Its notes carry the flag as written (`Note.Arg`: `-f`, `--force`, no `=value`, outside notes only) and `attachNotes` puts each on the raw line that holds a flag token with that text; the `Flag notes` row lists only the notes that cannot attach (no view, no arg, no such token, a second note for one line). Classified cards need no arg: a note rides on the value of the field its flag fills (`TestNotesHaveField`). curl keeps its request box and adds the fields it carries; the header drops a `where` part equal to the target name (curl host). The CLI name is a header `tool` chip. `execTokens.ts` holds the token colours; `font-semibold` there is exempt in check-ui-primitives.sh (U11).
- A gRPC status is `GrpcStatusBadge` (Studio): `grpcCodeClass` tone, `grpcCodeHint` tooltip, data font, "NAME (code)" (U185).
- A masked value's show and hide toggle is `ValueRevealButton`: "Show value" / "Hide value", eye flips, pressed when shown (U186).
- An approval footer's requester and button words come from `approvalRequester` and `approvalLabels` on desktop and phone (U187).
- A write's pending and error come from its TanStack mutation, never a hand ref: `useMutationAction(m)` for a mutation from a queries file, `useAsyncAction(fn)` for any other awaited call, `useTaskAction()` for one error surface fed by several writes; `describe` maps or hides the text, `cause` gives the coded error for branching. Overlapping runs of `useAsyncAction` and `useMutationAction`: latest wins (one action repeated). `useTaskAction` serves different writes: `pending` counts every in-flight run (unique `mutationKey`, `useIsMutating`) and a failure stays until `reset` or a run that starts with none in flight. `useGuardedDraft.save` takes its `saving` guard before `beforeSave` awaits. `useKeptReveal` drops a reveal that settles after `hide()` (generation counter). Secret-bearing mutations (typed password, URI, API secret) use `gcTime: 0` and reset after the write, the connection file dialog included. Keyed store surfaces, git-ui class state and synchronous failures stay outside (U188, U189, U51).
- An expiry clock reads `common.expires.status` with `formatElapsed` under an hour of life; a TTL counted in minutes or hours (key TTL, temporary variable) reads `formatCompactDuration` with `ceil`; a variable's time left reads `common.left.status` ("47m left").
- A numeric settings leaf keeps its range and default constants in `settingsDomain.ts`, a head row with `ResetToDefaultButton`, and `FieldError` in place of `FieldDescription`.
- Guards U110-U207 in check-ui-primitives.sh hold these rules with zero offenders; a real exception is a built-in exempt name or a reasoned PERMANENT line.

