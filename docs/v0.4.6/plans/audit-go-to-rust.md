# Audit: move Go backend parts to Rust now?

Base `4344f4d08`, branch `stream/audit-go-rust`. Question: which Go parts are cheaper to move to Rust now, so no adaptation is done
twice, and does that belong in this chapter.

**Answer: move nothing in this chapter.** Two reasons carry it.

1. Web app must run on the same backend until P968, so a service moved earlier exists twice, in Go and in Rust.
2. Most adaptation is already built and paid (P958), or survives a later move. What P960 to P967 still add and a later move throws
   away is under 1,000 lines (section 2, estimate). The backend has 242,853 production lines.

Three small Go fixes are needed whatever is decided (section 5). They are not moves.

Tags: **V** verified, with file:line, a count or a codegraph result (`cg`). **I** inferred. All hours are estimates.
Paths: `S:` is `apps/kira-space/internal/`, `I:` is `internal/`, `crates/` is `apps/kira-space-gpui/crates/`.
Codegraph read the main checkout, which was at the same commit.

## 1. Inventory

Non-test Go lines from `git ls-files`, `_test.go` excluded, comments and blanks included (V, counted). 252 directories hold Go files.

| Group | Dirs | Lines | Note |
|---|---|---|---|
| a. Shell, Wails | 7 | 2,978 | About 2,100 go with P968; the rest is reused by the sidecar |
| b. OS-bound | 21 | 10,147 | 1,779 are true OS drivers (group 1 in section 3) |
| c. Terminal, runner, phone | 17 | 16,514 | About 9,100 are `kira-runner`, a separate program |
| d. Git | 26 | 29,144 | |
| e. DB, API, Docker, exec | 39 | 71,072 | |
| f. ADE, agents, scripts, LLM | 62 | 67,911 | Small shared helpers counted here |
| g. Storage, config, settings | 14 | 23,138 | |
| h. Wire, bridge, sidecar | 15 | 21,949 | |
| **Production total** | 201 | **242,853** | |
| Test helpers in non-test files | 44 | 15,720 | Harness, fakes, fixtures |
| Outside the asked paths | 7 | 524 | Includes the Go catalog reader, 67 lines |

**`I:shell` is not all deleted.** `registry.go` 292, `quit.go` 200, `hotkey.go` 117, `accel.go` 56, `deps.go` 27: 692 lines
free of Wails that the sidecar uses today (V: `I:sidecar/hostadapter/windows.go:17`, `apps/kira-space/cmd/kira-backend/shell.go:52`).
`closeflush.go` (195) and `PersistBounds` (`I:shell/window.go:150`) are used too, but their files import Wails and need a split. Plan says "Wails-free pieces that Go still uses move first".

**Wails type outside the shell** (V). `application.Service` is named by `I:boundmethods`, `I:sidecar/dispatch.go`, `I:sidecar/run.go`,
`I:flowtest/coverage.go:15`, `cmd/genwire/gen.go`, `S:appwire`, `S:bridge/app.go` and `S:flowharness`. P968 must replace it with an own type, whatever
moves later.

**Build tags and cgo** (V)

| Package | Tags | cgo |
|---|---|---|
| `I:secrets` | `darwin && cgo`, `!darwin`, no-cgo darwin | Through `go-keychain` |
| `I:metrics` | `darwin && cgo`, `darwin`, other | Yes, 3 files |
| `S:localauth`, `S:imageclip` | `darwin && cgo`; darwin | Yes |
| `S:filehandlers` | `darwin && cgo && !server` | Yes |
| `I:fswatch`, `S:datagrip` | `darwin && cgo` | Through a library |
| `I:terminal`, `I:runner/daemon` | `linux \|\| darwin`, other | No |
| `I:agentsandbox`, `S:lannet`, `S:editorlaunch` | Per system | No |
| `I:shell`, `apps/kira-space` | `server`, `darwin && !server` | `unhide_darwin.go` |
| `I:sidecar` stdio; `I:kirapaths`; `cmd/kira-backend` | `unix`; `production`; `loopbacklan` | No |

One trap (V + I): `filehandlers` has its real driver only with `!server`. The sidecar must be built without the `server` tag on macOS, or "default app"
settings go dead. `docs/DEV_ENVIRONMENT.md` shows `-tags server` as the general build command. P967 must not copy it for the bundle.

### Packages

**a.** `I:shell` 2097, `apps/kira-space` 279, `cmd/gridsidecar` 210, `S:appshell` 134, `cmd/g1measure` 103, `I:desknotify` 85,
`I:windowsvc` 70

**b.** `I:agentsandbox` 1777, `I:fileservice` 1551, `S:datagrip` 1106, `I:metrics` 724, `I:fswatch` 695, `I:appupdate` 668,
`I:secrets` 569, `S:filehandlers` 429, `S:lannet` 375, `I:loginshell` 372, `I:keepawake` 305, `I:releaseline` 274,
`S:localauth` 255, `S:imageclip` 221, `I:logging` 163, `I:notify` 141, `I:procgroup` 140, `S:editorlaunch` 134,
`I:agentsandbox/sandboxtest` 110, `I:kirapaths` 91, `I:procroots` 47

**c.** `I:runner/daemon` 4004, `S:mobileweb` 2354, `I:terminal` 1856, `I:runner/client` 1826, `S:agentrunner` 1739,
`I:runner/proto` 1226, `I:runner/journal` 1194, `S:mobileterm` 817, `I:pairing` 361, `cmd/kira-runner` 213,
`I:runner/stopcli` 170, `I:runner/transport` 160, `I:runner/pack` 148, `I:termtext` 143, `I:runner/kiragit` 137,
`I:embedded` 95, `I:lenframe` 71

**d.** `S:gitsession` 9517, `S:gitrpc` 3037, `S:gitclient/porcelain` 2314, `S:gitreview` 2109, `S:githost/github` 1745,
`S:githost/azure` 1506, `S:gitclient` 1350, `S:gitpreflight` 985, `S:codeworkspace` 849, `S:gitops` 842, `S:gitwire`
731, `S:filesearch` 602, `S:githost` 538, `S:gitclient/catfile` 434, `S:gitclient/logsession` 409, `S:gitsearch` 401,
`S:gitaskpass` 394, `S:gitprepare` 385, `S:gitstore` 350, `S:graphplane` 294, `S:gitcred` 156, `S:crsnap` 90,
`I:gitremote` 54, `S:gitreview/migrations` 20, `S:gitpath` 19, `S:githost/providers` 13

**e.** `S:dbmcp` 10337, `S:execcmd` 5609, `I:docker` 4802, `S:adapters` 3898, `S:environments` 3362, `S:adapters/postgres`
2922, `S:adapters/mongo` 2922, `S:adapterhost` 2788, `S:apifiles` 2771, `S:page/wire` 2607, `S:adapters/mysqlfamily`
2567, `S:adapters/clickhouse` 2539, `S:adapters/sqlite` 2378, `S:adapters/redis` 2302, `S:connfiles` 2025, `S:postman`
1879, `S:adapters/kafka` 1480, `S:queryplan` 1467, `S:grpcclient` 1385, `S:connections` 1261, `S:httpclient` 1257,
`S:adapters/s3` 1100, `S:adapters/sqs` 992, `S:keptvars` 929, `S:maskreview` 890, `S:page` 880, `S:preconnect` 681,
`S:enginecache` 550, `S:mask` 424, `S:dbaudit` 419, `S:execrules` 399, `S:tree` 295, `S:tableref` 293, `S:maskrules`
239, `S:apiaccess` 170, `S:adapters/awscfg` 144, `S:adapters/relational` 41, `S:adapters/mysql` 34, `S:adapters/mariadb`
34

**f.** `S:ade` 27252, `I:scriptruns` 4688, `I:agentport` 3305, `I:scripts` 2795, `I:llmprompts` 2458, `S:taskfiles` 2438,
`I:harness/opencode` 2271, `I:agentmcp` 2053, `S:agentapi` 1724, `S:proof` 1546, `I:harness` 1455, `S:oplog` 1425,
`I:harness/claude` 1362, `I:agentcfg` 1298, `S:hosts/hostgit` 1079, `S:hosts` 831, `S:hosts/dockerhost` 727,
`S:hosts/hoststore` 705, `I:harness/claude/hooks` 682, `I:startupfail` 488, `S:hosts/hostplace` 472, `I:prompts` 468,
`S:openedfiles` 468, `S:adeflow` 444, `S:livework` 381, `S:taskfiles/store` 374, `S:agentnotify` 363,
`I:llmprompts/cmd/checkprompts` 285, `S:sessionrestore` 270, `S:cliprobe` 269, `I:agentctx` 234, `S:mcpauth` 227,
`I:approvals` 218, `I:toolexec` 209, `I:harness/claude/mcpinstall` 200, `I:runoutcome` 178, `S:filetypes` 178,
`S:agentusage` 172, `I:llmprompts/cmd/promptsizes` 162, `I:bytelru` 150, `I:harness/opencode/hooks` 146, `I:testx` 137,
`I:localsock` 136, `I:ids` 118, `I:mcphttp` 116, `I:harness/hookhttp` 108, `I:palette` 98, `S:prepared` 89,
`I:linewriter` 78, `I:harness/agentsvc` 73, `I:tokenauth` 72, `I:textloss` 72, `I:scripts/scriptstest` 61, `I:mcpcall`
50, `I:kiratime` 49, `I:credshape` 49, `I:layeringtest` 48, `I:jsonx` 37, `S:clisetup` 27, `I:filelock` 24,
`I:harness/providers` 13, `S:buildinfo` 6

**g.** `S:storage/repos` 9832, `S:configsync` 3498, `S:storage/model` 3306, `I:configfs` 1952, `I:kiraschema` 1700, `S:repocfg`
1253, `I:sqlb` 440, `I:appstorage` 407, `I:sqlitex` 327, `I:appsettings` 219, `S:config` 71, `S:repocfg/repocfgtest` 54,
`S:storage` 46, `S:storage/migrations` 33

**h.** `S:bridge` 12918, `S:appwire` 2483, `cmd/genwire` 1854, `S:bridge/adewire` 1719, `I:sidecar` 1276,
`I:sidecar/hostadapter` 405, `cmd/kira-backend` 236, `S:bridge/channeltypes` 211, `S:appboot` 209, `I:sidecar/hostcall`
184, `I:appevent` 181, `I:ipcerr` 149, `I:boundmethods` 67, `S:appcore` 50, `I:wireschema` 7

**Test helpers.** `S:adapters/testsupport` 4533, `S:flowharness` 4101, `I:flowtest/fakeagent` 1404, `I:runner/runnertest` 1380,
`S:ipcfixture` 1070, `S:flowharness/servers` 874, `S:flowharness/fakeaz` 606, `S:flowharness/fakehost` 506, `I:flowtest`
483, `I:flowtest/fakeprovider` 296, `S:apifiles/apifilestest` 122, `I:flowtest/fakeclock` 84,
`S:flowharness/cmd/flowservers` 76, `I:flowtest/notifysink` 70, `S:adapters/testsupport/cmd/testimages` 27,
`I:flowtest/fakeagent/cmd/fakeclaude` 14, `S:flows/windowflow` 3, `S:flows/reviewflow` 3, `S:flows/repoflow` 3,
`S:flows/proofflow` 3, `S:flows/promptflow` 3, `S:flows/notifyflow` 3, `S:flows/llmpromptsflow` 3, `S:flows/journeyflow`
3, `S:flows/harnessflow` 3, `S:flows/githostflow` 3, `S:flows/envflow` 3, `S:flows/dbmcpflow` 3, `S:flows/dbflow` 3,
`S:flows/configflow` 3, `S:flows/claudeflow` 3, `S:flows/captureflow` 3, `S:flows/appflow` 3, `S:flows/adeflow` 3,
`S:flows/usageflow` 2, `S:flows/termflow` 2, `S:flows/mobileflow` 2, `S:flows/httpflow` 2, `S:flows/grpcflow` 2,
`S:flows/gitflow` 2, `S:flows/dockerflow` 2, `S:flows/configsyncflow` 2, `S:flows/apiflow` 2, `S:flows/agentflow` 2

**Outside.** `scripts/releaseretention` 176, `apps/kira-space/tools/gendoctypes` 145, `packages/theme/src/i18n` 67,
`cmd/genwire/testdata/sample` 62, `scripts/releaseindex` 45, `apps/kira-space/frontend` 19,
`cmd/genwire/testdata/unsupported` 10

## 2. Adaptation map

"Paid" means built before this audit. "Lost" means thrown away once the Go side is gone. Sizes of unbuilt work are estimates.

| Phase | Adaptation | Go side | Rust side | Fate | Size |
|---|---|---|---|---|---|
| P958 | Pipe, frames, lanes, handshake | `I:sidecar` | `crates/kira-backend/src/sidecar/`, `frame.rs`, `message.rs` | Paid. Lost with the last Go service | Go 1,276; Rust 1,396 with 274 of tests |
| P958 | Type generator, schema hash | `cmd/genwire/main.go:64`, `gen.go:346` | `crates/kira-wire/src/generated/mod.rs:84` | Paid. Generator lost last; types stay | Go 1,854 |
| P958 | Host calls, 18 methods | `I:sidecar/hostcall/hostcall.go:128` | `crates/kira-backend/src/host.rs` | Trait and real bodies survive. JSON leg lost | Go 184 + 405 |
| P960 | Call, event and stream API; `Fake` | - | `backend.rs:31`, `fake.rs:95` | Survives: it is the seam | - |
| P960 | Event to query table | `S:bridge/channeltypes` | `kira-query/src/channels.rs` on `stream/p960` | Survives. Names a channel, not a side | about 240 |
| P960 | Local storage file | None: the web used the browser | `kira-core/src/persisted.rs:13` | Survives. Not a copy of Go state | - |
| P960 | Tabs, layout, settings slices | `S:bridge/tabs.go`, `layout.go` | `kira-core` slices | Survives. Client state over the same calls | - |
| P960 | Messages and formats | `packages/theme/src/i18n/catalog.go`, 94 non-test importers | `kira-i18n` | Survives. One file, `en.json`, two readers | Go 67 |
| P960 | Shortcut table | `I:shell/accel.go:35` | Generated by `scripts/generate-shortcuts.ts` | Rust survives, Go mirror lost | 56 |
| P960 | Boot on a Mac meets the Keychain | `S:appboot/appboot.go:95` | `crates/kira-backend/tests/sidecar/main.rs:7` (Linux only) | Test seam, lost later | about 40 |
| P961, P962 | Terminal output as base64 events, git and grid frames | `I:terminal`, `S:bridge` | Views over `Backend` | Survives. Encoding step lost | under 100 |
| P961, P962 | Screens call Go methods | 60 bound services, `S:appwire/appwire.go:770` | Generated calls | Survives | 0 |
| P964 | Real host-call bodies (17 of 18 answer `E_UNAVAILABLE`) | Callers unchanged | `crates/kira-app/src/host.rs:36` | Survives | 400 to 700 |
| P964 | Six new OS messages: notification click, open file, wake, dock reopen, late shortcut failure, native menu | Handlers in `cmd/kira-backend/shell.go` | `kira-app`, `kira-backend` | OS half survives, message half lost | 200 to 300 lost |
| P964 | Restart after a sidecar crash | - | `crates/kira-app/src/start.rs:8`: none today | All lost | 150 to 300 |
| P964 | Window open, close and quit protocol | `I:sidecar/hostadapter/windows.go` | `kira-core::windows` maps key to handle | Go decides. Rules are written once more later | 250 paid |
| P964 | Tab move with a live terminal | `I:terminal/move.go`, `S:bridge/tabs.go` | Trait in `kira-core` | Rust half survives | 0 lost |
| P967 | Bundle with a second program, its signing and Keychain identity | `I:secrets/keyring_darwin.go:12` | Packaging scripts | Lost | 50 to 100 |
| P967 | Updater waits for the wrong process | `I:appupdate/install.go:264` | - | Rust hands over its pid. Lost | about 15 |
| P966, P967 | Go flow tests against contract files | `I:flowtest/contract.go:75` | Rust reads the same 305 files | Files survive. Go normaliser is rewritten later | Go 483 |
| none | Phone server | `S:mobileweb` | No Rust client | No adaptation at all | 0 |
| none | File watching, keep-awake start and stop, metrics | `I:fswatch`, `I:keepawake`, `I:metrics` | No Rust work beyond the wake message | No adaptation at all | 0 |

Sum of the unbuilt "lost" rows: 455 to 855 lines (I). Paid rows are sunk: moving a service now does not return them.

### The two suggested candidates

**OS-bound services: mostly refuted.**

- File watching has only Go consumers: `fileservice`, config files, task files, git (V: cg, `Watcher` 11 callers, `fileservice.Service` 32 callers).
  In Rust, each event would cross the pipe back to Go. That is new throwaway work.
- Secrets: `Cipher` has 13 callers, `Encrypt` 11, `Decrypt` 8, all Go (V: cg). In Rust, either every decrypt becomes a host call or the key itself crosses the
  pipe. The first makes DB connect depend on the shell; the second weakens today's boundary.
- Keep-awake starts Apple's `caffeinate` as a child, tied to the sidecar pid (V: `I:keepawake/caffeinate.go:54`). No window or app identity is involved.
  It depends on settings and the live agent count, both in Go.
- Metrics matches processes by path "Kira Space" and takes agent and script roots from Go (V: `S:appwire/appwire.go:624`). App and sidecar in one bundle both match (I).
- "Not tested on macOS" is a test gap. Moving code does not test it.

**Terminal and phone broker: refuted for now.**

- Agent and script PTYs live in `kira-runner`, its own Go program. Only plain shells are local PTYs (V: `S:agentrunner/host.go:327`, `fleet.go:193`).
- `terminal.OpenParams` has 25 callers and `Backend` 11, in ADE, scripts and the runner (V: cg).
- The view adapts to bytes and events, not to PTY code. That work survives.
- Phone access reads settings, devices, ADE, script runs, approvals and terminals (V: `S:bridge/mobile.go:107`). It moves after them, not before.

### What the first look missed

1. **Window lifecycle and UI state.** The only place where decision logic sits on the far side of the pipe from its consumer. Best first candidate after
   P968. Not now: Wails uses the same code until then.
2. **Updater on GPUI is racy** (V in code, not run). `Stage` passes `os.Getpid()`, now the sidecar's pid (`I:appupdate/install.go:264`). The app calls
   `backend.shutdown()` as its last step (`crates/kira-app/src/main.rs`), so the sidecar always ends first. `scripts/install.sh:297` then sees the pid gone and
   `pgrep -x` for the app name (line 306) may still find the app. The update then fails with "was reopened before the update finished". The window is short,
   since the script polls once a second.
3. **The Mac now blocks the P960 boot check.** Join 1b boots `kira-app` with a temporary data directory. On macOS the sidecar opens the Keychain
   during boot, before any option can change that (`S:appboot/appboot.go:95`). The documented hang applies (I; I did not run it).
4. **`HelperNeedles`** (`I:metrics/ticker.go:13`) counts WebKit helpers. Dead after P968: delete there.

## 3. Candidate groups

**Hours basis (weak).** An agent writes about 1,000 lines in 1.5 minutes. Reading, compiling, testing and review are taken as 10 to 30 times that. This
gives 0.25 to 0.75 agent hours per 1,000 lines. No measured port exists. Owner checks on a Mac are extra.

| # | Group | Go lines | Coupling (cg) | Contract keys, flow tests (counted) | Hours | Saves now | Adds now | Needs first |
|---|---|---|---|---|---|---|---|---|
| 1 | OS drivers: `secrets`, `keepawake`, `localauth`, `imageclip`, `filehandlers` | 1,779 | `Cipher` 13, `Authorizer` 7, `Evaluate` 3, `WriteImages` 1 | 35 keys, capture and file dialogs included; fakes replace the OS | 1 to 2 | Under 50 lines | 5 or more host calls, a second copy for the web app | P964 |
| 2 | Metrics | 724 | `NewAppTicker` 1, `Ticker` 4 | 1 event | 0.2 to 0.6 | 0 | Root pids from Go | Runner state |
| 3 | Updater: `appupdate`, `releaseline` | 942 | `Checker` 10, `Installer` 4 | `appflow/update_test.go` | 0.3 to 0.8 | about 15 lines | Second copy; settings read | P967 |
| 4 | File access and watch: `fswatch`, `fileservice` | 2,246 | `Watcher` 11, `Options` 25, `Service` 32 | Indirect only | 0.6 to 1.7 | 0 | Event stream back into Go | d, f, g |
| 5 | Window lifecycle and UI state: `shell` rest, `hostadapter`, `windowsvc`, bridge tabs and layout | about 1,810 | `WindowRegistry` 5, `Windows` 5, tab and layout tables read only by their own bridge files | 17 keys; `windowflow` 17 tests | 0.5 to 1.4 | about 250 lines | Second copy; second owner of `kira.db`, or a new store plus data move | P968 |
| 6 | Terminal, runner, phone | 16,514 | `OpenParams` 25, `Client` 51, phone `Broker` 3 | 15 keys, 14 phone routes; `termflow` 58, `mobileflow` 29 | 4 to 12 | 0 | Second copy; launch calls from ADE | f, g |
| 7 | Git | 29,144 | `catfile.NewSession` 23, `gitrpc.Deps` 14, `GitWindows` 7 | 146 keys; `gitflow` 71, `githostflow` 17, `reviewflow` 36 | 7 to 22 | 0 | Second copy; ADE calls git in process | g |
| 8 | DB, API, Docker, exec | 71,072 | `adapterhost.Router` 9 | 188 keys; `dbmcpflow` 160, `dbflow` 77 | 18 to 53 | 0 | Second copy; seven or more drivers | 1, g |
| 9 | ADE, agents, scripts | 67,911 | Emitter 31, bound to most other groups | 527 keys; `adeflow` 256 | 17 to 51 | 0 | Everything | 4, 6, 7 |
| 10 | Storage, config, settings | 23,138 | `repos.Repos` 28, `storage.Open` 12, `SettingsRepo` 9 | 29 keys; `configsyncflow` 12 | 6 to 17 | 0 | Two writers on one database | None: it is the base |

Contract keys are matched by service name: 957 of 1,438 fall in a group, 481 are argument, form and other keys (V, counted).

**The knot is group 10.** One `*sql.DB` serves about 38 repositories (V: `S:storage/db.go:21`, `S:storage/repos/repos.go:14`). Settings are read by nearly
every group. Rust needs either a second connection to `kira.db`, or calls back into Go for each read. Until this is settled, only leaf services can move.

**macOS facts per group.** 1: Keychain item is tied to app identity; a new binary may prompt; Touch ID sheet from a child process is untested.
4: file events from a child process untested. 5: none known. 6: phone server may raise the local network prompt under a new identity (I).

**Libraries** (V: crates.io registry metadata, newest stable, 2026-12-23). All pass `scripts/checks/licensePolicy.json`. None is a community edition
by its metadata. I did not read each crate's source tree or its transitive licences.

| Need | Crate | Licence |
|---|---|---|
| Keychain | `security-framework` 3.7.0 (in our lock) or `keyring` 4.2.0 | MIT OR Apache-2.0 |
| Seal | `aes-gcm` 0.11.1 | Apache-2.0 OR MIT |
| Touch ID, power, pasteboard | `objc2-local-authentication`, `objc2-io-kit`, `objc2-app-kit` 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Process sampling | `sysinfo` 0.40.5 (0.31.4 in our lock) | MIT |
| File watching | `notify` 9.0.1 (in our lock), `notify-debouncer-full` 0.8.0 | CC0-1.0; MIT OR Apache-2.0 |
| PTY | `portable-pty` 0.9.0 (last release 2025-02) | MIT |
| Phone server | `axum` 0.8.9, `tokio-tungstenite` 0.30.0 | MIT |
| SQLite | `rusqlite` 0.44.0, `rusqlite_migration` 2.9.0 | MIT; Apache-2.0 |
| Git | `gix` 0.91.0; `git2` 0.22.0 | MIT OR Apache-2.0 |
| DB drivers | `tokio-postgres` 0.7.19, `mysql_async` 0.37.1, `mongodb` 3.11.0, `redis` 1.8.5, `clickhouse` 0.15.3, `rdkafka` 0.40.0, `aws-sdk-s3` 1.166.0 | MIT, Apache-2.0 or BSD-3-Clause |
| gRPC, HTTP, Docker, MCP | `tonic` 0.14.11, `reqwest` 0.13.5, `bollard` 0.22.0, `rmcp` 3.17.0 | MIT or Apache-2.0 |

- `git2` binds libgit2, which is GPL-2.0 with a linking exception. The crate's licence does not show that. Prefer `gix`, or keep driving the `git`
  program as Go does (I: from general knowledge, not checked here).
- The updater needs no library: it runs our own `install.sh`.

**Reuse check on these groups.** `docs/architecture/primitives.md` already has Rust owners for backend access, wire types, ids, timers, events, queries, clock,
texts and stored values. None covers a group above. A Rust file watcher would extend family `file-watch`; a Rust debounce must use `kira-core/src/timer.rs`.
`scripts/dedup/families.ts` has 43 `id:` entries and none guards a Rust service.

## 4. Seam readiness

**Exists** (V)

- `Backend` trait, `crates/kira-backend/src/backend.rs:31`. Two implementers: `Sidecar` (private) and `Fake`.
- `HostCalls` trait: the same Rust body serves a Go caller today and a Rust caller later.
- Contract files hold no Go. Views reach the backend only through `kira-query`.

**Missing** (V)

- **`Backend::Native` and its router table do not exist.** cg reports no `NativeBackend`; a text search for `Native` and `router` in `kira-backend` and
  `kira-app` finds nothing. Plan section 8 describes a wish, not code.
- No crate for services, no Rust contract runner, no Rust-owned wire module.

### Minimal design (I)

```rust
// crates/kira-backend/src/router.rs: third implementer of Backend, in the crate that owns it
pub trait Service: Send + Sync {
    fn methods(&self) -> &'static [&'static str];
    fn call(&self, method: &str, args: Json) -> Call<Json>;
}
pub struct Router { go: Arc<dyn Backend>, native: HashMap<&'static str, Arc<dyn Service>> }
```

- `call_raw` looks up the method, else asks `go`. Streams, windows, quit and shutdown go to `go` until their owner moves.
- `events` must stay one queue. The trait promises that an event sent before a result is queued before that result (`backend.rs:35`). The router
  can keep that per side, not across sides. The first moved service must not rely on order against a Go event.
- Services live in a new crate that depends on `kira-backend`. `kira-app/src/start.rs` builds the router. Views see no change.
- Go code that needs a moved service calls it as a host call, through `hostcall.Methods`. Each such call is throwaway. So a service moves only when its Go callers are few.
- It extends the "Backend access from Rust" row in `primitives.md`. No second client, codec or fake.
- Size: 150 to 250 lines with tests. Build it with the first real service, not before: with no service it is unused scaffolding.

### What the first move forces

1. **Type source.** `genwire` reads `appwire.Wired.Bound()` (`cmd/genwire/main.go:64`, `appwire.go:770`). A removed service loses its Rust types.
   Fix: on the flip, its generated module becomes a hand-owned module in `kira-wire`, and `genwire` maps shared types to it through the existing
   `handWritten` table (`cmd/genwire/shapes.go:22`). One direction per type, never both.
2. **Schema hash.** It covers generated modules, so every flip changes it. App and sidecar ship together, so users see nothing.
3. **Coverage check.** `flowtest.CheckCoverage` walks bound methods, so the service leaves it silently. Its contract keys need a Rust writer.
4. **Rust contract runner.** Go's normaliser masks ids, times and paths (`I:flowtest/contract.go:128`). A Rust service needs the same rules plus a scenario
   driver. The Go file is part of 483 lines. Until it exists, "must pass the same file" cannot be checked.
5. **Go flow tests that use the service inside a larger scenario** need a Go fake, or they stop. Leaf services avoid this.

## 5. Recommendation

| Rank | Group | When | Reason | Cost | Saves |
|---|---|---|---|---|---|
| 1 | 5. Window lifecycle, UI state | Later: first after P968 | Its only consumer is then Rust. Small, and has contracts | 0.5 to 1.4 h plus seam work | about 250 lines and one round trip per close |
| 2 | 1. OS drivers | Later: Touch ID, clipboard and file handlers early; Keychain with the last `Cipher` user | Few callers for the first three | 1 to 2 h | Removes most cgo |
| 3 | 3. Updater | Later, after P967 has shipped once | Belongs to the app process | 0.3 to 0.8 h | Pid hand-over |
| 4 | 10. Storage, settings | Later, before the large groups | Everything reads it | 6 to 17 h | Opens the rest |
| 5 | 8, 7, 6, 9 with 2 and 4 | Later, own chapters | No GPUI adaptation is at stake | 47 to 141 h | Sidecar can go |
| - | Wails shell, `appshell`, Wails adapters, bench commands | Never: deleted | P968 | 0 | - |
| - | `kira-runner` | Open, question 2 | Also runs inside Linux containers | - | - |

**"Do nothing now" against "move now".**

| | Do nothing now | Move group 1, 3 and 5 in this chapter |
|---|---|---|
| Throwaway written later | 455 to 855 lines | About 100 to 250 of those avoided (I) |
| New throwaway | 0 | Go copy kept to P968, 5 or more host calls, a contract runner built under time pressure |
| Tests | Go flows and both UI drivers check one backend | P966's run on both drivers would compare two backends |
| Fault finding | One new thing: the UI | Two at once |

Do nothing wins. The real cost of waiting is small: some window rules are written again, once.

### Do these in this chapter: fixes, not moves

1. **Now, before join 1b runs on a Mac: a sidecar build that never opens the Keychain.** `secrets.NewInsecure` exists for harnesses
   (`I:secrets/cipher.go:40`). `appboot.Start` calls `secrets.New()` itself, so an option set after boot is too late. Let `Start` take the cipher constructor and
   choose the insecure one behind a build tag, as `cmd/kira-backend/network_loopback.go` does with `loopbacklan`. No environment variable: macOS ignores that on
   purpose. About 40 lines; both `Start` callers change (`main.go:66`, `cmd/kira-backend/main.go:42`). It also removes one of two reasons the sidecar tests
   are Linux only. The other is `/proc/<pid>/environ`.
2. **P967: pass the app's pid to the installer** instead of `os.Getpid()`. About 15 lines. Wails keeps its own pid.
3. **P968: delete `HelperNeedles`** and replace Wails' `application.Service` type.

### If the owner still wants a move in this chapter

Only group 5 is defensible, and only after P968.

| Placement | Effect on numbers |
|---|---|
| New phase after P960 | P961 to P970 become P962 to P970: `SPEC.md` rows at lines 70 to 78, and the range in line 16. References: `HANDOVER.md:38`, `P959.md:163,390,392,402`, `P960.md:13,141,243,245,256,259,374`, `gpui-migration-plan.md:591`, `gpui-review-strategy.md:6,209,210,211` |
| New phase after P964 | P965 to P970 become P966 to P970: `SPEC.md` lines 73 to 78 and 16. References: `P960.md:243` (P967), `gpui-review-strategy.md:6,210,211` |
| "P968 Part 2" | No number shifts. An agent may split a phase this way. New scope still needs the owner's yes |

`SPEC.md:16` also says P957 to P970 are M1 to M13. A new phase breaks that mapping; a Part 2 does not. Comments in P960's stream branches may cite numbers too.

**Risk to the P961 and P962 streams.** Six writers share `kira-app/src/slices.rs`, `en.json` and `gpui-pending.json`. `kira-ui`, `kira-core`, `kira-query` and
`Cargo.lock` are frozen after P960. A backend move beside them would touch the lock (new crates), `kira-wire` (every stream rebuilds), `start.rs` and maybe `channels.rs`.
That breaks the freeze. So no move may overlap P961 or P962.

## 6. Open questions for the owner

1. Agree that no backend service moves in this chapter, with window lifecycle first after P968?
2. Must `kira-runner` move at all? It is about 9,100 lines, a separate program, works over its own protocol and also runs in Linux containers. It could stay
   Go for good.
3. Is a test-only sidecar build with the insecure key acceptable? Production scripts would never set the tag. A packaging check should prove it.

## Not verified

- Nothing was built or run on macOS: no Keychain, Touch ID, file events or update test.
- The Keychain hang is taken from `docs/DEV_ENVIRONMENT.md` and the test file.
- Hours have no measured basis. Caller counts are codegraph's static edges.
- `kira-query` and `kira-i18n` facts come from the unlanded branch `stream/p960` at `053e0e4d0`.
