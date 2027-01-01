# UI conventions

Rules the GPUI app and the phone follow: copy, i18n, consistency. GPUI component and layout
rules are in [`gpui-ui.md`](gpui-ui.md).

### Copy and i18n (P265)

- All user-visible text lives in one catalog, packages/theme/src/i18n/en.json; the GPUI app, the phone (vue-i18n 11, Composition API, JIT compile, no eval) and Go read it.
- English ships; a new locale is a second file next to en.json, and Go reads the same file for native text.
- t(key, params?) is a global typed function; MessageKey is every leaf path of en.json, so an unknown key fails vue-tsc/tsgo. A numeric params.count formats with locale digit grouping and selects the plural branch.
- Components must import t from '@theme/i18n'; never use $t, and never use useI18n() outside the i18n folder (U68).
- CatalogText puts an element inside a sentence via named slots, so a sentence never splits across literals. Import it from '@theme/i18n/CatalogText.vue', not the index, because the index must stay free of .vue so workers and Node test code can import it. It needs app.use(i18n).
- The phone runs app.use(i18n) in mobile/main.ts.
- Never call t() at module scope; it runs at render or call time (U70).
- Never translate values that drive logic (enum values, status ids, persisted strings, testids); translate only the label shown for them.
- The GPUI app has a pseudo locale (`Translator::pseudo`) that wraps each message as ⟦…⟧; the UI driver's `pseudoLocale` turns it on. The phone has no test hook, so the static guard covers it.
- packages/workbench/src/testing/ui/copyCoverage.ts (setPseudoLocale, expectCatalogText) fails a GPUI spec on visible letters outside a pseudo-locale marker.
- Catalog keys follow <namespace>.<area>.<surface>.<element>.<role>, camelCase segments, depth 3-6, named for meaning and never for the English text.
- Key namespaces are: automations, backend, common, docker, format, git, mobile, shared, space, studio, theme, workbench.
- Key roles are: label, tooltip, aria, placeholder, title, option, status, announce, confirm, body, hint, description, emptyHint, error, empty, loading, example.
- Confirm dialogs use the key group <surface>.<x>Confirm.{title,body,confirm}. Identical text is one key (C3). Shared vocabulary goes in common.*, or <namespace>.common.* inside a module; format.* holds format.ts word templates.
- Use sentence case everywhere (capitals only for first word, proper nouns, acronyms); the native macOS menu (backend.menu.*) is title case.
- Use the single character … on an action only when it opens a dialog or picker needing more input. Loading text always ends with …; placeholders never do.
- No trailing period on labels, buttons, menu items, tooltips, titles, placeholders, options, status words or announcements. Sentences (body, hint, description, emptyHint, error) end with a period. Confirm titles end with ?.
- Use typographic quotes “ ” around a named instance and ’ in contractions; no straight quotes.
- Use contractions can’t, couldn’t, isn’t; the words cannot and could not are banned. Use British spelling (colour, cancelled, behaviour).
- Copy must not use &, (s), e.g., an Error: prefix, or OK/Yes/No buttons (use the verb). Use ' — ' between clauses and ': ' before backend error detail.
- Counts with a noun are plural messages with {count}; sizes, dates and durations come from format.ts.
- Name placeholders in camelCase; a user-provided name in prose is “{name}”. Resolved script variables keep VarText inside a CatalogText slot. Never build a string by concatenating translated parts.
- Join policy: fragments are one message (a unit, label prefix, parenthetical, arrow, separator or added punctuation goes into a site message with placeholders or a pair message: common.dotPair, common.withDetail, common.commaPair, common.dashPair). Whole sentences join through joinSentences() from @theme/i18n, since the sentence separator is locale-dependent. A variable-length list of facts joins with ' · ', lines with '\n'. Whitespace padding around one t( call is layout and allowed.
- UI-visible English never sits outside the catalog, packages included: tables hold message keys and the message is built at call time.
- An icon-button tooltip and accessible name share one key (.tooltip), phrased as the action label with no shortcut text; the chord chip follows the label inside the tooltip.
- Confirm dialogs: title is '<Verb> <object>?'; body names the instance in “ ” and states the consequence; irreversible actions add common.confirm.irreversible; buttons are Cancel plus the title’s verb.
- Empty states read 'No <items> yet' when the user can create one, else 'No <items>'; filtered-empty is 'No matches'.
- Error copy: action failed is 'Couldn’t <verb> <object>.' or with ': {error}'; a blocked precondition is 'Can’t <verb>: <reason>.'; a query load failure is 'Couldn’t load' plus a Retry action.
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
- xterm needs its own locale pack when adding a locale.

- GPUI app: `kira-messages` reads the same `en.json`, and `kira-i18n` re-exports it. `build.rs` writes one constant per key, `catalog::<top key>::<REST_OF_KEY>` (camelCase to SNAKE_CASE; two keys with one name fail the build), so a missing key is a compile error; N29 refuses a hand-made `Message` elsewhere. A `backend.*` message with placeholders also gets a struct in `text::backend`, a field per placeholder, so the Rust backend cannot miss or invent one. `Translator::t` takes named `Arg`s: a `Count` is grouped in the locale and `count` picks the branch, as on the web. A parameter missing at a call panics in debug builds and shows `{name}` in release. `check-catalog.ts --unused` counts `module::NAME` uses in `.rs` files.
- GPUI formats: `kira-i18n::format` ports `format.ts` and `number.ts` with `now` and the zone as arguments. `testdata/format-cases.json` (written by `crates/kira-i18n/scripts/format-cases.ts` under Bun, `en-US` and `de-DE`, zones UTC and Europe/Berlin) is read by the crate's tests and by `format.spec.ts`. It holds macOS ICU's answers; `format-cases.linux.json` holds only the cases Linux ICU answers differently, applied over it by `format.spec.ts` on Linux. Run the script on macOS after changing the case list, then on Linux. Known ICU differences, ignored by the comparison on punctuation only: `formatDateTime` (Bun joins date and time with ` at ` and a plain space before AM/PM, ICU4X with `, ` and U+202F), `formatWeekdayDate` and `formatZonedWeekdayClock` (comma and period around the weekday). `formatCurrency` knows the dollar's place only as prefix (`$0.42`) or, for `de` and the languages that follow its pattern, suffix (`0,42 $`); the symbol itself is always `$`.

### Consistency conventions (P266)

- Consistency conventions are enforced by guards: scripts/check-ui-primitives.sh (Vue rules over the phone, `ade/v2`, packages/workbench and packages/theme), scripts/check-conventions.ts (N rules), internal/conventiontest (G1-G3, G5-G8), Biome noConsole, golangci sloglint.
- Each convention guard keeps a named exemption list with a reason per entry; an entry that exempts nothing fails, so the lists only shrink.
- The UI uses one glyph set: codicons, referenced by bare names (e.g. trash, not codicon-trash).
- Use simple-icons for third-party brand marks and seti for file types.
- The phone allows @lucide/vue only inside vendored packages/theme/src/components/ui/** (guard U72).
- The concept-to-icon table is ICON in packages/theme/src/icons.ts; a concept uses its row everywhere, and a kind of thing (file, engine) uses its kind icon.
- Icon names gear, settings, kebab-vertical and pencil are banned.
- In Vue, no 'codicon-…' string literals outside CodiconIcon.vue, Spinner.vue and the theme package (guard U73).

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
- E_CONFLICT means a state precondition failed, such as a stale baseHash. The desktop tests it with `is_conflict` (`kira-core` `behaviour/action.rs`).
- E_CONTRACT means a caller bug (the UI always sets the value).
- User-visible error messages are catalog text via ipcerr.T(code, key, params) (adapters.T for adapters); raw text from outside Kira (driver, server, git, OS) stays verbatim.
- ipcerr.Contract(format, args…) and ipcerr.Required(field) produce E_CONTRACT with English developer text.
- Message catalog keys use the prefixes backend.studio.*, backend.space.*, backend.core.*, backend.error.*; Go sends non-error text (preview blockers, run notes) the same way.
- Convention check G1 flags a literal message, and G2 flags an "E_…" literal outside codes.go and the generated `apps/kira-space/internal/flowharness/wiretypes`.
- errorText(err) in bridge/codedError.ts shows the error message; E_CONTRACT wraps it in common.error.contract.body.
- Retry is shown only when isRetryable(code); never for E_NOT_FOUND, E_CONTRACT, E_BAD_REQUEST, E_FORBIDDEN, E_UNAUTHORIZED, E_UNSUPPORTED, E_READ_ONLY, E_TOO_LARGE, E_CONFLICT.

- A load failure shows in place with Retry. A dialog action failure shows in the dialog, which stays open; a field failure shows under the field.
- In the web code, use bridge/log.ts logWarn/logError instead of console.* (enforced by Biome noConsole).
- Never use bare void control.x() calls (U77) or empty .catch(() => {}) handlers (U81).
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
| Git view state | `ViewState` (`kira-git-state/src/view_state.rs`) |
| Files under KIRA_SPACE_HOME | Atomic write (`internal/fileservice`) |
| LLM prompt overrides | `<home>/config/prompts/llm-prompts.json` (`internal/fileservice`), see "App prompts" |

- Settings sections and leaves are camelCase and new booleans are positive; api.disableCookieJar keeps its name because renaming it rewrites user data.
- Adding a setting requires: Go model, default and validation; leaf upsert; zod schema and default in packages/shared/domain/settings.ts; GPUI settings pane field; catalog keys; reset control; flow test.
- prefers-reduced-motion: reduce zeroes transitions and animations in base.css, except Spinner.
- Module actions (`app.new`, `app.newAlternate`, `app.import`, `app.environments`) map per module in packages/shared/domain/moduleShortcuts.ts, generated into `kira-core` as `MODULE_SHORTCUTS`.
- Guard N19 fails when a generated `ShortcutId` has no display site in a GPUI crate and no reason in `SHORTCUT_NO_CONTROL`.
- Guard N20 fails on a `<style>` block in a `.vue`/`.astro` file without a leading `Kept CSS: <reason>` comment, a static `style="..."` attribute in a template, and a tracked `.css` outside `docs/` that is not in `CSS_FILES_OK`. Bound `:style` stays allowed for runtime values.
- Guard N21 fails on a phase id (`P<n>`), a plan section mark (`§` outside a `*.md §` ref), a plan iteration (`iter<n>`), a plan decision id pair (`G24 D15`), a review or decision id (`I2-28`, `T2-5`, `OQ-3`) or a `docs/v<ch>/`/`plans/P<n>` pointer in a comment line of tracked sources. A comment says why; history lives in git and `docs/history/`. A comment that must name one (a percentile such as `P99`) carries `conventions-allow N21: reason`.
- Guard N22 fails on a comment that ends mid-sentence or holds an unmatched bracket. A code literal with an odd bracket goes in backticks. `conventions-allow N22: reason` on the block's first line or the line before skips it.
- Guard N23 fails on a comment-only line over 100 columns (tab width 4). URL, single-token and directive lines are exempt; `conventions-allow N23: reason` on the line or the line before skips it.
- Both app menus carry View: Command palette and Find.
- The command palette lists only commands with no other entry point (no visible button, menu-bar item or chord).
- Persistence ids are TEXT UUID (v7 for new keys; legacy v4 rows stay valid, `ids.IsUUID` accepts any version). See "Ids".
- New timestamp columns are INTEGER unix ms named *_at; older TEXT ISO columns stay as legacy, and N7 refuses new ones.
- Migrations are named NNNN_<phase>_<slug>.sql.
- File access goes through `internal/fileservice`; G8 bans direct `os` file calls, `filepath` walks and globs, `io/ioutil`, `renameio` and `internal/fswatch` imports outside a reasoned allowlist (see File service (P700)). G4 is retired.
- G5: no CLI credential access under githost/, internal/cliprobe, internal/docker, internal/harness/claude, internal/harness/opencode, internal/agentport and configsync (see `docs/architecture/cli-credentials.md`).
- File naming: .vue files PascalCase; .ts files camelCase with role suffixes .worker, .check; colocated tests are <module>.spec.ts, never .test.ts (N1, N2).
- Name helper folders lib/, never util, utils or helpers (N3).
- Stores live in state/ and workbench composables in behaviour/; a Pinia id is the export name without use/create and Store, camelCase (N4).
- Short SHA is 7 characters (GPUI `short_sha`, Go `gitclient.ShortSHA`, U82); Docker ids stay 12.
- A list that grows with user data is virtual or capped; GPUI limits are in `apps/kira-space-gpui/bench/limits.json`.
- Every debounce, poll, tick and UI delay in the web code is a TIMING key (packages/theme/src/timing.ts, packages/workbench/src/behaviour/timing.ts), and sort comparators end on a stable key.

## Phone design rules

For the Vue code. Guards in scripts/check-ui-primitives.sh hold them.

- Buttons are borderless (toolbar) or outlined (dialog variants); no filled button. Emphasis is the border, and a dialog footer has one emphasised button.
- A dialog's header X is its dismiss; no footer Cancel or Close. A dirty dialog asks before discarding.
- Disabled controls show their reason.
- Status tones: running info, succeeded ok, waiting or partial warn, failed error, idle or unknown neutral (`@theme/lib/statusTone`).
- Opacity never marks muted or state; a tone does.
- Identifiers (ids, shas, branches, refs, paths) use the data font; counts, sizes and dates come from the shared formatters (packages/theme/src/format.ts; `kira-i18n::format` in the GPUI app).
- Relative time has one vocabulary, `relativeTimeOptions()` in packages/theme/src/format.ts (floor; m, h, d, mo, y; past "ago", future "in"). formatCompactDuration uses ceil for TTLs.
- Removing a stored secret is Delete.
