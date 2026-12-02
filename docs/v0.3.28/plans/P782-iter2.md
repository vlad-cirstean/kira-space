# P782 (iter2): stdlib cookie jar, drop cookie inspector

Owner mark (2026-12-02, feature removal audit A9, simplify): swap forked `httpclient/cookiejar` for
stdlib `net/http/cookiejar`, drop `Entries`/`Delete` and cookie inspector pane; keep clear-jar and
disable-cookie-jar setting. Base: `chapter/v0.3.28` at 3a823cbfa (P781 landed: `timeline.go` and
`TimelinePane.vue` gone, `hops.go` added, migration 0119). Replaces `plans/P782.md`, written before
P781. Every file/line reference below re-checked against 3a823cbfa.

## Changes from iter1

- Per-hop cookie capture now lives in `hops.go` (P781), not `timeline.go`. With CookiesPane gone it
  has no reader (evidence below), so it goes: `hops.go` keeps redirects only, no httptrace at all.
- Saved tabs on a removed `cookies` pane: migration `0120_p782_drop_cookies_pane.sql`, same pattern
  as P781's 0119. No schema `.catch`, no frontend restore test.
- Timeline mentions gone from every edit (P781 removed them). `ResponsePane.vue` binds
  `RESPONSE_PANE_OPTIONS_WITH_COOKIES` today (`:313`), so the template binding changes too.
- `common.sent.status` loses its only user (CookiesPane): delete it.
- `TestSend_ConcurrentRedirectChainsDoNotRace` loses its subject (hop log mutex vs. the
  `WroteHeaderField` goroutine): delete it.

## Interpretation

- Fork exists only for `Entries`/`Delete` (`entries.go`). `jar.go` is stdlib Go 1.27.3 bar the
  `ascii` import path (`ARCHITECTURE.md:747-748`). `go.mod` is `go 1.27.3`. Swap is an import change.
- Inspector pane = `CookiesPane.vue`, both modes:
  - request mode: jar listing for the URL, per-cookie Remove, Clear all, filter;
  - response mode: per-exchange sent/received cookies (`Response.SentCookies/ReceivedCookies`).
- Keep: send/store (jar on/off, ephemeral incognito jar, host/path scoping, process-wide shared jar),
  `HttpService.ClearCookies`, `disableCookieJar` (global `ApiPane.vue`, per-request
  `RequestSettingsPane.vue`), `Response.Redirects` and the redirect caption.
- Clear-jar loses its only UI (CookiesPane's Clear all). New home: button in
  `RequestSettingsPane.vue` under the cookie-jar row, same confirm dialog. OQ2.
- Clear with stdlib jar: unchanged mechanism. Stdlib jar has no Clear; `ClearJar` already swaps
  `sharedJar` for a fresh `mustJar()` under `jarMu`. Keep `jarMu`, `sharedJar`, `mustJar`,
  `currentJar`, `jarFor`, `ClearJar`; only their type becomes `*net/http/cookiejar.Jar`.

## Cookie capture: what loses its reader

Readers found by codegraph (`Cookie`, `sentCookies`, `receivedCookies`, `HttpCookieWire` callers)
and confirmed by grep of `[Ss]entCookies|[Rr]eceivedCookies|HttpCookieWire|httpclient\.Cookie`:

- `Response.SentCookies/ReceivedCookies`: read only by `CookiesPane.vue:115-116` and the
  `ResponsePane.vue:72-74` badge. `agentapi.Result` (`agentapi/types.go:148-168`) copies no cookie
  field; no MCP tool, llmprompt or e2e-real reads them. Written by `client.go:377-378`, masked by
  `bridge/http.go:254-262`, nilled by `repos/response_history.go:121-122`, asserted by
  `client_test.go:375-377`, `send_test.go:258-265` and contract `api-cookie-jar.json`. All go.
- `httpclient.Cookie`: used by `JarCookies` (goes), `bridge.Cookies/DeleteCookie` (go), hop log
  sent/received (goes), `send_test.go:292` (goes). Goes, with `sentCookiesFromHeaderValue`,
  `receivedCookiesFromHeader`, `sameSiteString`, `formatCookieExpires`, `entrySameSite`.
- `HttpCookieWire` (TS): `apiControl.ts`, `cookies.ts`, `CookiesPane.vue`, unit spec. Goes.
- `hops.go`: `sentCookieValues`, `received`, `sentCookies()`, `receivedCookies()`, `finishFinal`
  (only records the final hop's Set-Cookie and status; status of the open hop is never projected),
  `trace()` (`WroteHeaderField`, Cookie only). All go. `client.go`'s `httptrace` import and the
  attach after `DumpRequestOut` go with `trace()`. The mutex goes too: with no trace hook, only
  `checkRedirect` (inside `client.Do`, caller goroutine) and `Send` touch the log.
- Cookie masking (`maskSecrets` loops): its fields are gone. Set-Cookie values stay masked through
  `resp.Headers` (`bridge/http.go:247-249`).

What a user still sees: final hop's Set-Cookie in Headers pane (one row per value) and Raw pane.
Lost: Cookie header the jar adds (Raw request dump runs before the jar), and redirect hops'
Set-Cookie (Timeline showed them until P781). OQ1.

## Public suffix

No behaviour difference. Fork and stdlib share the same `jarKey`/`PublicSuffixList` code;
`mustJar` passes `golang.org/x/net/publicsuffix.List` to both. Keep it: stdlib `New(nil)` accepts
`Domain=com` and replays to every `.com` host. `golang.org/x/net` stays a direct require
(`go.mod:65`, `publicsuffix` still imported); `go mod tidy` must show no diff.

## Stored data, migration

- Jar: in-memory, process-wide, never persisted. Nothing to migrate.
- `api.disableCookieJar` setting: unchanged key, unchanged meaning.
- `response_history.snapshot_json` rows hold `sentCookies`/`receivedCookies`. `encoding/json` and
  TS ignore unknown keys; rows age out. No rewrite (same call as P781 Q3 for `timeline`).
- Tab state: `requestPane: 'cookies'` and `responsePane: 'cookies'` live in `tabs.state_json`.
  Dropping the enum member makes `safeParse` fail in `parseStateWith`
  (`packages/workbench/src/tabs/types.ts:69`) and the whole tab vanishes on restore. v0.3.28 is a
  patch of 0.3, so 0.3.27 installs carry such rows. Fix: migration, P781's pattern.

  `apps/kira-space/internal/storage/migrations/0120_p782_drop_cookies_pane.sql`:

  ```sql
  -- P782: the Cookies panes are gone; tabs left on them reopen on Params and Body.
  UPDATE tabs SET state_json = json_set(state_json, '$.requestPane', 'params')
  WHERE kind = 'http-request' AND json_extract(state_json, '$.requestPane') = 'cookies';
  UPDATE tabs SET state_json = json_set(state_json, '$.responsePane', 'body')
  WHERE kind = 'http-request' AND json_extract(state_json, '$.responsePane') = 'cookies';
  ```

  Register in `migrations/embed.go` after `:46`:
  `{Version: 120, Name: "p782_drop_cookies_pane", File: "0120_p782_drop_cookies_pane.sql"},`.
  Multi-statement files are normal (`0117` has 12). No schema change: `testdata/schema.sql` and
  `kiraschema_gen.go` untouched. No migration-count test exists (P781 touched only the SQL file and
  `embed.go`; grep of `119`/`0119` across storage, tests, scripts finds only `embed.go`). No
  migration test: two one-condition `UPDATE`s, below the unit-test bar (P781 precedent). Drops with
  the 0.3 chain at the next minor bump.
- Saved requests (`api_items`): pane fields are UI-only, not saved. No effect.

## License

- `apps/kira-space/internal/httpclient/cookiejar/LICENSE` (BSD-3, Go Authors) leaves with the
  directory, as does the `internal/ascii` copy.
- `NOTICES.md`, root `LICENSE`: no cookiejar entry (grep). Nothing else to remove.
- `.golangci.yml:42-44`: exclusion rule (comment, `path`, `linters`) for the vendored files goes.

## Inventory

### Delete whole files

| File | LoC |
|---|---|
| `apps/kira-space/internal/httpclient/cookiejar/jar.go` | 585 |
| `apps/kira-space/internal/httpclient/cookiejar/entries.go` | 97 |
| `apps/kira-space/internal/httpclient/cookiejar/punycode.go` | 151 |
| `apps/kira-space/internal/httpclient/cookiejar/internal/ascii/print.go` | 63 |
| `apps/kira-space/internal/httpclient/cookiejar/LICENSE` | 27 |
| `apps/kira-space/internal/httpclient/cookiejar/jar_test.go` | 1433 |
| `apps/kira-space/internal/httpclient/cookiejar/entries_test.go` | 74 |
| `apps/kira-space/internal/httpclient/cookiejar/example_test.go` | 65 |
| `apps/kira-space/internal/httpclient/cookiejar/punycode_test.go` | 161 |
| `apps/kira-space/internal/httpclient/cookiejar/dummy_publicsuffix_test.go` | 21 |
| `apps/kira-space/internal/httpclient/cookiejar/internal/ascii/print_test.go` | 95 |
| `apps/kira-space/internal/httpclient/cookies_test.go` | 55 |
| `apps/kira-space/frontend/src/studio/views/httprequest/CookiesPane.vue` | 288 |
| `apps/kira-space/frontend/src/studio/views/httprequest/cookies.ts` | 71 |
| `apps/kira-space/tests/contract/api-cookie-jar.json` | 80 |

3,366 LoC (source 1,282, tests 2,004, contract 80).

### New file

`0120_p782_drop_cookies_pane.sql` (5 lines, above).

### Go edits

- `apps/kira-space/internal/httpclient/cookies.go` (186): import `net/http/cookiejar` instead of the
  fork. Delete `Cookie` (`:13-27`), `JarCookies` (`:76-102`), `entrySameSite` (`:104-116`),
  `DeleteJarCookie` (`:118-123`), `sentCookiesFromHeaderValue` (`:132-143`),
  `receivedCookiesFromHeader` (`:145-166`), `sameSiteString` (`:168-179`), `formatCookieExpires`
  (`:181-186`). Keep `jarMu`, `sharedJar`, `mustJar`, `currentJar`, `jarFor`, `ClearJar`. Comments:
  `currentJar` (`:50`, "jarFor/JarCookies/DeleteJarCookie all" becomes "jarFor and ClearJar");
  `ClearJar` (`:125`, "the stdlib jar has no Clear"). ~-120.
- `apps/kira-space/internal/httpclient/hops.go` (104): rewrite to redirects only (~30 LoC):

  ```go
  package httpclient

  import "net/http"

  type hopLogCtxKey struct{}

  // hopLog is one Send's redirect record, installed on sendCtx and inherited across redirect hops
  // (net/http builds each next request with ctx: ireq.ctx). checkRedirect closes the open hop; it and
  // Send both run on the caller's goroutine inside client.Do, so no lock.
  type hopLog struct {
  	hops []RedirectHop // open hop last; its Status is set when it closes
  }

  func newHopLog(url string) *hopLog { return &hopLog{hops: []RedirectHop{{URL: url}}} }

  // closeHop: resp is the redirect that ended the open hop, nextURL the request about to be issued.
  func (l *hopLog) closeHop(resp *http.Response, nextURL string) { ... }

  // redirectHops is every closed hop; non-nil empty when no redirect happened.
  func (l *hopLog) redirectHops() []RedirectHop { ... }
  ```

  `hopRecord`, `finishFinal`, `sentCookies`, `receivedCookies`, `trace`, `sync`, `httptrace`,
  `textproto` imports go. ~-75.
- `apps/kira-space/internal/httpclient/client.go` (511):
  - drop `SentCookies`/`ReceivedCookies` and their comment (`:77-84`);
  - Send comment `:281-290`: keep the first sentence (one hop log, inherited via `ireq.ctx`,
    `Redirects` projects it); drop the ClientTrace/DumpRequestOut paragraph;
  - drop `:321-323` (trace attach) and the `net/http/httptrace` import (`:16`, sole use);
  - drop `:360-362` (`finishFinal` and comment);
  - return literal: drop `:377-378`, realign.
  `redirectHeaderNamesCtxKey` comment (`:87-89`, "sibling to hopLogCtxKey") stays true. ~-25.
- `apps/kira-space/internal/httpclient/options.go` (233): comment `:166-168` becomes "Before
  closeHop below: net/http returns the 3xx itself as the response, so it is the final hop, not a
  redirect; closing it would list it in Redirects." `:160-162`, `:179-183` unchanged. ±3.
- `apps/kira-space/internal/httpclient/client_test.go` (646):
  - `TestSend_FollowRedirectsOff` (`:351-380`): drop `http.SetCookie` (`:357`) and the
    `ReceivedCookies` assert (`:375-377`); comment `:351-354`: "Redirects empty also catches
    closeHop running on the ErrUseLastResponse path";
  - `TestSend_CookieJarReplaysAcrossSends`: drop the unused `wantSentCookie` field (`:435`) and its
    table values (`:437-439`); comment `:457-458` becomes "assert the redirect hop carried it";
  - delete `threeHopChain` and `TestSend_ConcurrentRedirectChainsDoNotRace` (`:588-646`): their only
    subject was the hop log mutex against the `WroteHeaderField` goroutine, both gone. Redirect
    statuses stay covered by `TestSend_RedirectChain` (`:20`). Drop `sync` import (sole use `:617`);
    `fmt` stays (`:77`). OQ5. ~-65.
- `apps/kira-space/internal/bridge/http.go`:
  - delete `HttpCookiesArgs`, `HttpCookieDeleteArgs`, `Cookies`, `DeleteCookie` (`:186-218`); keep
    `ClearCookies` (`:220-223`) with a one-line comment: thin bound method, no RunOp (touches no
    connection, no network I/O);
  - `maskSecrets` doc `:225`: drop "and cookies"; drop the P90 comment and both cookie loops
    (`:254-262`). ~-45.
- `apps/kira-space/internal/storage/repos/response_history.go:121-122`: drop the two cookie nil
  lines. -2.
- `apps/kira-space/internal/flows/httpflow/send_test.go` (464), `TestCookieJar` (`:214-331`):
  - drop `cookieContract` (`:217-221`) and its 4 calls (`:236`, `:238`, `:261`, `:263`); keep the
    sends (`:236` becomes a plain `send`, `echo` at `:237` becomes unused: drop it);
  - "default settings keep no jar": drop the `Http.Cookies` list check (`:242-245`); echo and
    recorder checks stay;
  - "jar on sets and replays": drop `ReceivedCookies`/`SentCookies` asserts (`:258-260`,
    `:264-266`); `cookieEcho` a=1 stays;
  - "scoping": unchanged;
  - "list delete clear" (`:287-315`) becomes "clear empties the jar": `cookieEcho(srv.URL)` has a=1
    and p=2 (echo path covers both scopes), `ClearCookies`, then `cookieEcho(srv.URL)` is empty;
  - "incognito cookie never reaches the shared jar" (`:317-330`): replace the `Http.Cookies` list
    with `cookieEcho(srv.URL)` having no `inc` key;
  - header comment `:216`: UI half is `http-request.spec.ts` "cookie jar is opt-in per request" and
    "Clear cookie jar asks first and clears".
- `send_test.go` `TestConcurrentSendsSharedJar` (`:375-428`): drop the `Http.Cookies` listing block
  (`:403-418`); the final echo loop proves all n cookies sit in the shared jar. `bridge` and
  `httpclient` imports stay (other tests use them).
- `.golangci.yml:42-44`: delete exclusion rule and comment. -3.
- `flowharness/harness.go:515-518`: unchanged (`ClearCookies` stays). Coverage
  `TestEveryBoundMethodAndRequestHasAFlow`: `Cookies`/`DeleteCookie` leave the bound set,
  `ClearCookies` still called in `TestCookieJar`. `flows/coverage` has no cookie exemption.
- `apps/kira-space/internal/storage/migrations/embed.go:46`: register 120 (above).

### Frontend edits

- `packages/shared/domain/http.ts` (449): delete `HttpCookieWire` (`:100-114`) and
  `HttpResponseWire.sentCookies/receivedCookies` with doc (`:134-138`). Drop `'cookies'` from
  `httpRequestPaneSchema` (`:237-243`) and `httpResponsePaneSchema` (`:252-258`). Comments
  `:234-236` and `:245-251`: no widening history; state that migrations 0119 and 0120 move stored
  `'timeline'`/`'cookies'` values, so no stored tab fails to parse. `:354-355` unchanged. ~-30.
- `apps/kira-space/frontend/src/studio/views/httprequest/HttpRequestView.vue` (588): drop imports
  `refDebounced` (`:30`), `TIMING` (`:31`), `CookiesPane` (`:57`), `useJarCookies` (`:58`);
  `requestCookiesCount` (`:204`); `cookies` item in `REQUEST_PANE_OPTIONS` (`:227-232`);
  `effectiveDisableCookieJar`, `resolvedCookiesUrl`, `cookiesUrl`, `jarCookies` (`:259-264`);
  `<CookiesPane>` (`:552-561`). `resolvedTab` (`:183`, `:509`) and `settingsStore` (`:256`) keep
  other users. ~-30.
- `apps/kira-space/frontend/src/studio/views/httprequest/ResponsePane.vue` (499): drop
  `useSettingsStore` import (`:20`, sole use), `CookiesPane` import (`:30`), `settingsStore` and
  `effectiveDisableCookieJar` (`:39-42`), `responseCookiesCount` (`:71-74`),
  `RESPONSE_PANE_OPTIONS_WITH_COOKIES` (`:93-104`); template `:313` binds `RESPONSE_PANE_OPTIONS`;
  drop `<CookiesPane>` (`:449-455`). ~-30.
- `apps/kira-space/frontend/src/studio/views/httprequest/state.ts` (283): drop
  `invalidateJarCookies` import (`:27`) and call with comment (`:216-218`); `cookieFilter` field and
  default (`:115`, `:123`); `setCookieFilter` (`:240-242`) and its return entry (`:251`). Comment
  `:206`: "noteSendRecorded/invalidateJarCookies below ran" becomes "noteSendRecorded below ran".
  ~-10.
- `apps/kira-space/frontend/src/studio/views/httprequest/RequestSettingsPane.vue` (386): add the
  clear action after the cookie-jar `FieldDescription` (`:368-374`), before Edit global defaults
  (`:376-384`):
  - shadcn-vue `Button` (`variant="toolbar"`, `size="kira"`, `class="self-start"`, `CodiconIcon`
    `clear-all` size 13), `data-testid="http-settings-clear-jar"`, label
    `studio.http.settings.clearJar.label`;
  - always enabled (jar is process-wide; with no `Entries` the pane cannot know it is empty);
  - `useMutation` (TanStack) with `mutationFn: () => control.httpClearCookies()`, `:pending` bound
    to `isPending.value`; no query to update (no jar listing remains);
  - confirm first via `useConfirmDialogStore().confirm` (title `clearJar.confirm.title`, message
    `joinSentences(t('studio.http.settings.clearJar.confirm.body'), t('common.confirm.irreversible.body'))`,
    `confirmLabel` `common.action.clear.label`, `tone: 'danger'`), copied from
    `CookiesPane.vue:89-107`; `mutation.reset()` before `mutateAsync`, `.catch` swallows (shown
    below);
  - error: `Alert strip variant="error"` with `data-testid="http-settings-clear-jar-error"`
    showing `mutation.error.value.message`;
  - one `FieldDescription` under it: `studio.http.settings.clearJar.description`.
  Tailwind utilities only, no scoped style. Imports: `control` from `../../bridge/control`,
  `useMutation` from `@tanstack/vue-query`, `Alert`/`AlertDescription` from
  `@theme/components/ui/alert`, `CodiconIcon` from `@theme/CodiconIcon.vue`, `joinSentences` from
  `@theme/i18n`, `useConfirmDialogStore` from `@workbench/state/confirmDialog`. ~+40.
- `apps/kira-space/frontend/src/studio/bridge/apiControl.ts` (383): drop `HttpCookieWire` import
  (`:32`), `httpCookies`, `httpDeleteCookie` (`:107-115`); keep `httpClearCookies` (`:116`); comment
  `:105-106` becomes one line (not through the op scheduler, so no opId/tabId). ~-12.
- Comment-only: `apps/kira-space/frontend/src/studio/api/state/apiQueries.ts:1-2` (drop "jar
  cookies" and `views/httprequest/cookies.ts`); `packages/workbench/src/components/SettingsShell.vue:144`
  and `packages/workbench/src/state/createSettingsStore.ts:76` (name `RequestSettingsPane.vue` only).
- `packages/theme/src/i18n/en.json`: delete `studio.http.cookies` (11 strings),
  `studio.http.pane.cookies` and `common.sent.status` (sole user `CookiesPane.vue:235`). Add under
  `studio.http.settings`:
  - `clearJar.label`: "Clear cookie jar";
  - `clearJar.description`: "Removes every cookie the jar holds, for every host.";
  - `clearJar.confirm.title`: "Clear cookie jar?";
  - `clearJar.confirm.body`: "Every cookie for every host is removed."
  Keep `common.action.clearAll.label` (`StudioMcpKeptPane.vue`), `common.action.clear.label`,
  `common.confirm.irreversible.body`, `studio.settings.api.cookieJar.description`,
  `workbench.apiImport.cookieJar.body`. No other locale file. `check-catalog --unused` is the gate.

### Test edits

- `apps/kira-space/tests/ui/studio/http-request.spec.ts` (920):
  - delete "the response Cookies tab renders sent and received cookies" (`:605-666`);
  - delete "the request Cookies tab shows the jar-off state by default" (`:667-680`);
  - delete "Remove sends the exact domain and path of the cookie" (`:721-785`);
  - rewrite "the cookie jar is opt-in and the empty sent list says why" (`:682-719`) as "the cookie
    jar is opt-in per request" (J-HTTP-040 kept): send once, assert the `IPC.httpSend` call's
    `options` has no `disableCookieJar` (inherits); Settings segment, untick
    `http-settings-disableCookieJar-inherit`, click `http-settings-disableCookieJar`; send again,
    assert `options.disableCookieJar === false`. Drop `contract` import (`:4`, sole use `:691`).
    Backend half: `TestCookieJar`;
  - add "Clear cookie jar asks first and clears": Settings segment, click
    `http-settings-clear-jar`, cancel in confirm dialog: no `IPC.httpClearCookies` call; click
    again, confirm: exactly one call. Backend half: `TestCookieJar` "clear empties the jar".
- `apps/kira-space/tests/ui/copy-coverage.spec.ts:467`: drop `'cookies'` (settings pane covers the
  new button text).
- `apps/kira-space/tests/ui/studio/control-sizing.spec.ts:421`: drop `'http-request-pane-cookies'`.
- `apps/kira-space/tests/ui/support/ipcChannels.ts:426-429` and `mockRuntime.ts:374-377`: drop
  `httpCookies`, `httpDeleteCookie`; keep `httpClearCookies`; comment "the cookie jar's clear call".
- `apps/kira-space/tests/unit/studio/bridge-unwrap.spec.ts:88-89`: drop `'httpCookies'`,
  `'httpDeleteCookie'`.
- `apps/kira-space/tests/unit/studio/api-server-state-refresh.spec.ts` (144): drop
  `describe('jar cookie list')` (`:116-143`), `HttpCookieWire` import (`:8`), `cookies` dynamic
  import (`:32-34`), `removeQueries(['httpJarCookies'])` (`:46`); header comment (`:1-4`) names only
  the history list. Drop helpers left unused (lint shows). ~-36.
- Visual: `tests/visual/studio/http-request-view.spec.ts-snapshots/http-request-view-at-rest-visual-linux.png`
  loses both Cookies segments. Re-record only if `fc-match sans-serif` prints `Inter`
  (DEV_ENVIRONMENT "visual"): `bun run build:test && bunx playwright test --config=apps/kira-space/playwright.config.ts --project=visual tests/visual/studio/http-request-view.spec.ts --update-snapshots`.
  Otherwise leave it; PR CI fix loop re-records (P781 precedent).

### Docs

- `docs/ARCHITECTURE.md:151`: "Redirect hops are recorded by checkRedirect in
  internal/httpclient/hops.go; Send installs no httptrace and records no timing beyond total elapsed
  (P781, P782)."
- `:744`: drop "jar cookies (`['httpJarCookies', url]`, fed by a debounced resolved URL)," from the
  P175 list.
- `:747-748`: replace both bullets with one: shared jar is stdlib `net/http/cookiejar` with
  `golang.org/x/net/publicsuffix.List`; in-memory, process-wide, never persisted; Clear swaps in a
  fresh jar (stdlib has no Clear); incognito sends use a throwaway jar; Kira never lists or deletes
  single cookies.
- `:1063`: delete (no trace remains). `:1064`: "Hops are bucketed by checkRedirect;
  Response.Redirects derives from the log."
- `:1070`: drop "and cookie values".
- `:4276-4287` (Known open item): title "Response bodies and gRPC response messages reach `kira.db`
  history unmasked"; drop the "jar-cookie bridge … unmasked" clause; drop "or a `Set-Cookie`"
  (response headers, Set-Cookie included, are masked by `maskSecrets`); closing note scans
  body/message only.
- `site/src/content/docs/docs/studio/api-client.mdx` (after `:74`): one line: the request's
  Settings segment has Clear cookie jar, which empties the jar for every host; the jar lives in
  memory only.
- `README.md`, `docs/DEV_ENVIRONMENT.md`, `site/.../reference/settings.md`: no change (no inspector
  mention).
- `docs/history/**`, `docs/HISTORY.md`: never edited. `SPEC.md` Result: orchestrator.

Totals: ~3,366 LoC whole files + ~480 LoC in edits removed; ~80 added (hops.go body, migration,
clear button, 2 UI tests, i18n).

## Frontend rules

No new store, no new composable. Clear button: shadcn-vue `Button`, Tailwind utilities, TanStack
`useMutation` (server-state write), existing `useConfirmDialogStore`. Removing `cookieFilter`
shrinks `useHttpRequestViewStore`; no concern added.

## Owner questions (defaults applied)

1. OQ1. Drop response-side Cookies segment and all sent/received capture (`hops.go` cookie log,
   `SentCookies`/`ReceivedCookies`, `httpclient.Cookie`, `HttpCookieWire`, cookie masking)?
   Default yes: CookiesPane is their only reader. Cost: the jar-added Cookie header and redirect
   hops' Set-Cookie show nowhere; final hop's Set-Cookie stays in Headers and Raw.
2. OQ2. Where does Clear cookie jar live? Default: request Settings segment, below the cookie-jar
   checkbox. Alternatives: `Settings > Api` (draft-and-save form, poor fit for an immediate action)
   or a command palette entry.
3. OQ3. Show Set-Cookie headers in a dedicated view? Default no; Headers pane lists every value and
   has a filter.
4. OQ4. Tabs saved on a removed Cookies pane: migration 0120 moves them to Params/Body (P781's
   pattern). Default yes.
5. OQ5. Delete `TestSend_ConcurrentRedirectChainsDoNotRace`? Default yes: the hop log is touched
   by one goroutine once the trace goes. Alternative: keep it as a -race smoke test.
6. OQ6. Simpler still: derive `Redirects` from the `resp.Request.Response` chain net/http keeps,
   deleting `hops.go` and `hopLogCtxKey`. Default no: keeps P781's tested redirect path; revisit in
   a later simplify pass.

## Grep gate

Raw output, repo root:

```sh
rtk bypass git grep -n -E 'httpclient/cookiejar|JarCookies|DeleteJarCookie|DeleteCookie|HttpCookiesArgs|HttpCookieDeleteArgs|httpCookies\b|httpDeleteCookie|CookiesPane|useJarCookies|invalidateJarCookies|deleteJarCookie|clearJarCookies|httpJarCookies|HttpCookieWire|[Ss]entCookies|[Rr]eceivedCookies|sentCookieValues|finishFinal|WroteHeaderField|httpclient\.Cookie\b|cookieFilter|api-cookie-jar|studio\.http\.cookies|pane\.cookies|pane-cookies|common\.sent\.status|\.Entries\(u\)' \
  -- . ':!docs/history' ':!docs/HISTORY.md' ':!docs/v0.3.28'
```

Pass: no output.

Plus:

- `test ! -e apps/kira-space/internal/httpclient/cookiejar`
- `rtk bypass git grep -n 'httptrace' -- apps/kira-space/internal/httpclient` prints nothing.
- `rtk bypass git grep -n '"net/http/cookiejar"' -- apps/kira-space/internal/httpclient` hits
  `cookies.go` only.
- `rtk bypass git grep -n 'publicsuffix.List' -- apps` hits `cookies.go` only.
- `rtk bypass git grep -n "'cookies'" -- packages/shared apps/kira-space/frontend apps/kira-space/tests`
  prints nothing; `git grep -n "'cookies'" -- apps/kira-space/internal/storage/migrations` hits
  `0120` only.
- `rtk bypass git grep -n 'ClearCookies\|httpClearCookies' -- apps` hits `bridge/http.go`,
  `harness.go`, `send_test.go`, `apiControl.ts`, `RequestSettingsPane.vue`, `ipcChannels.ts`,
  `mockRuntime.ts`, `http-request.spec.ts`.
- `go mod tidy && git diff --exit-code go.mod go.sum`.

## Checks (implementer, once at end)

- `go build ./...`, `go vet ./apps/kira-space/internal/httpclient/... ./apps/kira-space/internal/bridge/...`
- `bun run lint:go` (exclusion rule gone; no new findings)
- `go test -race ./apps/kira-space/internal/httpclient/...`; `go test ./apps/kira-space/internal/bridge/... ./apps/kira-space/internal/storage/...`
  (every storage test runs migrations, 0120 included)
- `go test -p 1 ./apps/kira-space/internal/flows/httpflow/... ./apps/kira-space/internal/flows/coverage/...`
- `go test ./packages/theme/src/i18n/...` (catalog)
- `bun run typecheck`, `bun run lint` (biome, check-catalog `--unused`, check-docs), `bun run lint:dead`
  (knip), `bun run build`, `bun run test:unit`
- Targeted Playwright (`bun run build:test` first, `--project=ui`):
  `studio/http-request.spec.ts`, `copy-coverage.spec.ts`, `studio/control-sizing.spec.ts`,
  `ui-leftovers.spec.ts` (`http-settings-edit-global` cursor, `:789`). Full UI and visual run in PR CI.
- Grep gate above.

## Commits (one sequential Sonnet implementer)

1. `refactor!: use stdlib cookie jar, drop cookie inspector`: every Go, frontend, i18n, migration and
   test edit above, file deletions, `.golangci.yml`, visual baseline if re-recorded. One commit:
   removing `Cookie`/wire fields breaks Go and TS builds until both sides and tests move together.
   Footer
   `BREAKING CHANGE: the HTTP request and response Cookies panes are removed; Clear cookie jar moves to the request Settings segment.`
2. `docs: stdlib cookie jar and clear-jar location`: `ARCHITECTURE.md`, `api-client.mdx`.

Pre-commit hook must pass on both, no `--no-verify`.

## Risks

- Redirect regression in `hops.go` rewrite: `TestSend_RedirectChain`, `TestSend_FollowRedirectsOff`
  (Redirects empty on the `ErrUseLastResponse` path), `send_test.go` `TestRedirects`, P781's
  redirect-caption UI specs cover it.
- Migration misses a tab shape: `kind = 'http-request'` and `$.requestPane`/`$.responsePane` match
  0119 and `httpRequestTabStateSchema` keys (`http.ts:354-355`).
- en.json hand edit: catalog checks validate JSON, order and unused keys.
