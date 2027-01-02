# Dev environment

How to build, run and test this repo in whatever sandbox/container a session happens to be in —
credential and tooling constraints, container quirks, per-subsystem run instructions. Not app
facts: those live in `docs/ARCHITECTURE.md` and its topic files in `docs/architecture/`. Not team process: that lives in `CLAUDE.md` and
`docs/WORKING_AGREEMENT.md`.

## Check the OS at session start

`uname -s`. A real Mac session carries full capabilities and permissions — the real macOS
Keychain, Colima for containers. A Linux sandbox/container session is the constrained case: every
restriction in this file assumes Linux unless its own section says otherwise. Check once, before
assuming a constraint below applies to the current session.

Container sessions have a Claude login via env. Never assume none: verify with the probe in "Real `claude` tests".

## The user cannot run anything in the sandbox

No shell, commands, kill, manual cleanup, tests or scripts in this container. An agent runs it, or
hands it off to the user's own machine/VM. Never ask the user to run a command in the sandbox.

## GitHub Pages

`.github/workflows/pages.yml` (P280, GitHub Pages deploy) is live. Remaining steps to go live:

1. In GitHub: Settings > Pages > Build and deployment > Source = GitHub Actions.
2. Pages deploys only via the dispatch `release-on-merge.yml` sends after each chapter merge, or
   by hand: run the "Pages" workflow on `main`. The `github-pages` environment accepts deployments
   from `main` only, by default. A run from another branch fails unless that branch is added under
   Settings > Environments > github-pages.
3. Open `https://vlad-cirstean.github.io/kira-space/`.

## Branches, chapter PR, release (P330)

- `.githooks/pre-push` runs `scripts/check-push-refs.sh` first. It refuses a push to any branch but
  `main` and `chapter/v<major>.<minor>.<patch>`. Tags and deletes pass. A session handed a
  `claude/*` working branch pushes to the chapter branch instead: `git push origin HEAD:chapter/vX.Y.Z`.
- Next version when the user names none: `git fetch --tags origin && git tag -l 'v*' --sort=-v:refname | head -1`, patch plus 1.
- `gh pr create` uses GraphQL, which returns 403 in cloud sessions. Open the chapter PR over REST:
  `gh api repos/vlad-cirstean/kira-space/pulls -f head=chapter/vX.Y.Z -f base=main -f title=vX.Y.Z -f body='…'`.
- After that, nothing is manual: `pr-auto-merge.yml` squash-merges once the required checks pass, and
  `release-on-merge.yml` tags and releases. Flow and recovery: `docs/PACKAGING.md` §7.

## Presentation screenshots and site check (P280)

- `bun run screenshots` (`scripts/screenshots.sh`) captures every shot into `screenshots/`
  (gitignored, nothing committed; CI builds the published set): the phone app in WebKit, the app
  from `kira-testhost`'s rendered pixels (Linux, needs the GPUI headless packages). One app spec:
  `KIRA_SHOTS=1 sh scripts/test-ui-gpui.sh <file>`. Never run it beside a UI suite in the same
  checkout. Output is lossless WebP, never PNG (guard N15). WebKit frames the window pictures.
- `bun run site:shots:fill` checks every manifest id has its files: exit 1 on a missing one. In CI
  it runs with `--fallback <dir>`: last-good copy, else placeholder, exit 0. Under `CI=true` it
  exits 1 when a shot still has no image: a placeholder there hid a capture failure before.
- PR CI's `visual` job runs the same command, so a failing shot blocks the PR before Pages.
- Install Keychain dialog image (`site/src/assets/install/keychain-access.webp`) is user-supplied
  WebP, committed. Missing file fails every site build. Folder prompt is prose only, no image.
  `KIRA_SITE_SHOTS=placeholder` does not lift this.
- Local site with no images: `bun run site:dev` serves placeholders and warns per missing file.
  `site:build` fails on a missing image; `KIRA_SITE_SHOTS=placeholder bun run site:build` uses
  placeholders. For real images run `bun run screenshots` first.
- Add a shot: an entry in `site/src/data/shotCapture.ts`, copy in `site/src/data/shots.ts`, a
  `shoot(page, '<id>', consoleErrors)` call in the spec, a `<DocShot id="<id>" />` or hero use.
- Clear generated shots with `find screenshots -mindepth 1 -maxdepth 1 ! -name assets -exec rm -rf {} +`
  (never delete `screenshots/assets/`, it is tracked).
- Determinism check: run `bun run screenshots` twice and `cmp` every file in `screenshots/`. A diff
  means a nondeterministic input; fix the cause, never add tolerance. A live clock input
  (approval expiry countdown) is fixed by the launch's `clockTime`; the app's virtual clock moves
  only when a shot advances it.
- Shot flows: `apps/*/tests/screenshots/*.shot.ts`. The app decodes mock replies strictly: a
  missing field shows as an alert or an empty list, so look at the picture of a new shot.
- `bun run site:check` builds the site, then runs the 375 px and 1280 px WebKit checks.
  `bun run site:dev` serves it locally.
- Site visual baselines (`site/tests/visual.spec.ts-snapshots/`) are recorded on Linux in this
  sandbox and skipped elsewhere. They stay PNG: Playwright `toHaveScreenshot` writes PNG only. Refresh only for an intended change:
  `bunx playwright test --config=site/playwright.config.ts visual --update-snapshots` (after
  `bun run site:build`).
- `bun run site:build` runs `astro check`, the build, then `site/scripts/check-icons.ts` (one icon source) and `check-share-image.ts` (share image matches its recorded input hash).
  `bun run site:share-image` regenerates the share image and its `.sha256` sidecar (needs Chromium).
  Root `lint` runs `site/scripts/check-docs.ts`
  (docs style lint); run it alone with `bun site/scripts/check-docs.ts`. Its spec runs in `test:unit`.
  A `sources:` path that does not exist fails lint.

## Docker (for the Go container suites and Docker flow tests)

- **Claude Code on the web's Linux containers**: `docker` is preinstalled but the daemon isn't
  running and there's no systemd. Start it directly, as root: `nohup dockerd > /tmp/dockerd.log 2>&1 &
  disown`, then check `docker info` / `/tmp/dockerd.log` for `"API listen on
  /var/run/docker.sock"`. Once per fresh container.
- **The Docker module's real-engine test needs the daemon up** (P200): `go test -race -v
  ./internal/docker/... ./internal/shell/...`; `TestEngine` skips without `dockerd`, so confirm it
  shows `--- PASS`, not `SKIP`.
- **Studio Docker flow tests need the daemon up too**; see "Studio flow
  suites (P232)" below.
- **The other dev environment (macOS) uses Colima** (`colima start`) — not `dockerd` directly, and
  no systemd there either.
- **Docker Hub blob downloads are blocked here.** `production.cloudfront.docker.com` (the CDN every
  Hub blob redirects to) and `quay.io` both 403 through the outbound proxy, so a direct pull
  resolves the manifest but never fetches a layer. **`mirror.gcr.io` is not blocked** —
  the test fixtures use plain Hub names. Run `bun run test:images` once per session: it pulls every
  pinned image from the mirror in parallel (60s cold, 7.5 GB) and re-tags it to the plain name. The list
  comes from `testsupport.Images()`. `alpine:3.20` and `bash:5.2` keep only their `mirror.gcr.io/library/`
  name: the flow harness runs them by that name.
  Rule: a Docker Hub *official* image (no namespace — `mariadb`, `mysql`, `postgres`, `redis`,
  `mongo`) lives under `library/` on the real registry, so the mirror path needs that prefix. An
  already-namespaced image (`clickhouse/clickhouse-server`, `confluentinc/cp-kafka`,
  `localstack/localstack`) mirrors at the same path with no prefix. Confirmed for every image this
  repo uses. ClickHouse needs one further workaround on top — see the ClickHouse section below.
- **Docker Hub `429 toomanyrequests`** fails Go tests that pull `confluentinc/cp-kafka` or postgres.
  Not a code fault. Run `bun run test:images` (mirror pull) first, then rerun later if it persists.

## `apps/kira-space/tests/ipc/` — building and testing in this environment (P50, updated P57, backend moved to Go P58f)

See `docs/architecture/testing.md` for what this tier is and why its fixture is generated
rather than hand-written. This section is only about running it here.

- **Neither `xvfb` nor a browser is needed.** `bun run test:unit` checks that each committed
  `<adapter>.fixture.ts` matches its Go JSON copy under `internal/ipcfixture/testdata/`
  (`tests/unit/studio/ipc-fixture-sync.spec.ts`).
- **Generation is Go.** `apps/kira-space/internal/ipcfixture`'s per-adapter test (`clickhouse_test.go`,
  `kafka_test.go`, `mariadb_test.go`, `mysql_test.go`, `redis_test.go`, `sqs_test.go` — postgres and
  sqlite generate no fixture of their own, see `docs/architecture/testing.md`) drives the real
  `adapterhost`/`adapters` stack against a real container and writes
  `apps/kira-space/tests/ipc/<adapter>/<adapter>.fixture.ts`.
- **Regenerating a fixture**: `KIRA_IPC_FIXTURES=write go test ./apps/kira-space/internal/ipcfixture/...`
  writes each `<adapter>.fixture.ts` via `write.go`'s `mustMarshalNoEscape` (`SetEscapeHTML(false)` +
  typed structs, never maps, since Go's `encoding/json` otherwise escapes HTML and sorts map keys).
  Run `bunx biome check --write` on the result afterward — formatting only, content unchanged.
- **All six adapters' fixture generators run for real here** against containers pulled via
  `mirror.gcr.io`. ClickHouse needs no extra work this time, unlike the old TypeScript tier:
  `testcontainers-go/modules/clickhouse` doesn't hardcode a restrictive `Ulimits`. Kafka's capture
  has one quirk of its own: a read fans across both partitions and interleaves by arrival, not
  key/offset, so the fixture sorts the captured page by key, and the consumer group's coordinator
  host:port is frozen the same way ClickHouse's `.inner_id.<uuid>` is.
- **There is no one-off capture mode yet** (P58f D15's own gap, see the Docker section above):
  `KIRA_IPC_FIXTURES=write` only regenerates the six fixtures already committed under
  `apps/kira-space/tests/ipc/`. Capturing a fresh shape for a new `tests/ui/` fixture needs that
  mode written first.

## ClickHouse — testing in this environment (P36, its workaround resolved P58f)

See `docs/architecture/adapters.md`'s ClickHouse section for the adapter's own design facts.

- This sandbox's `ulimit -Hn` is fixed at 20000 and can't be raised even as root (a plain `docker
  run` with no custom ulimits works fine), which broke the old JS tier: `@testcontainers/clickhouse`
  hardcoded `.withUlimits({nofile: {hard: 262144, soft: 262144}})`. The Go side
  (`apps/kira-space/internal/adapters/testsupport/clickhouse.go`, used by both
  `internal/adapters/clickhouse` and `internal/ipcfixture`) needs no equivalent workaround:
  `testcontainers-go/modules/clickhouse` doesn't hardcode a restrictive `Ulimits`, so this sandbox's
  ceiling never becomes a problem. If a future container image or module version reintroduces one,
  `testcontainers-go`'s own `WithHostConfigModifier` on the generic container option is the fix.

## SQLite — testing in this environment (P35)

- Coverage lives in `apps/kira-space/internal/adapters/sqlite/*_test.go` (`bun run test:go`), no
  Docker: `modernc.org/sqlite` (pure Go, no cgo) against a real `t.TempDir()` file.

## kira.db schema identifiers (P553)

- After a schema change regenerate the Go identifiers: `go generate ./internal/kiraschema` (same as
  `go test ./apps/kira-space/internal/storage -run 'TestKiraSchema|TestSchemaSnapshot' -update`). Commit
  `internal/kiraschema/kiraschema_gen.go` and `storage/testdata/schema.sql`. Without it `TestKiraSchemaGenerated` fails.

## Secrets / `KIRA_INSECURE_SECRETS` (P25, moved to Go in P52/P57)

See `docs/architecture/storage.md`'s Databases and secrets section for the cipher, the key and the envelope. Here:

- **There is no Linux keychain backend at all** (no `gnome-keyring`/`kwallet` probing) — set
  `KIRA_INSECURE_SECRETS=1` before launching the app (`bun run dev`, the Go binary directly, or
  `t.Setenv("KIRA_INSECURE_SECRETS", "1")` in a Go test) on any Linux box to opt into the dev-only
  fallback. Kira Space needs it on Linux too (P447: saved script secrets); its flow harness sets it.
- Without it, Linux secret storage is **unavailable** — a password-bearing save fails visibly
  rather than silently falling back to plaintext. Deliberate, not a bug to work around.
- **On macOS the app ignores the variable outright** — it uses the real Keychain, so leaving it set
  accidentally can never weaken it. `apps/kira-space/tests/ui/studio/secrets.spec.ts`'s "keychain
  available" scenario guards this.

## The git module — running and testing it here (G1-G34, updated P79; moved to Kira Space, P100)

See `docs/architecture/git.md` for what it is and why. This section is only about
running it here. **As of v1.9 P100, the whole module lives under `apps/kira-space`, not
`apps/kira-space`** — every path and env var below was retargeted at Part 1/Part 2, not left as
historical prose.

- **`go test ./apps/kira-space/internal/git...` needs a real `git` on `PATH` and nothing else** —
  no Docker, no container, no display. Each test builds its own repository under
  `t.TempDir()`, and cases that need `git` self-skip without it. The app's own floor is **git
  2.38** (`merge-tree --write-tree`), so an older `git` skips more than it runs rather than failing
  informatively.
- **`KIRA_SPACE_HOME` scopes the instance lock, not just the database.** The single-instance flock
  is `${KIRA_SPACE_HOME}/app.lock`, so two `KIRA_SPACE_HOME`s are two fully independent backends
  and a test never contends with a `bun run dev` session. Anything needing a server builds
  one over its own temp `KIRA_SPACE_HOME` — never the fixed path.
- **A test binary panics if it resolves an app home with `KIRA_SPACE_HOME` unset** (`kirapaths.Home`, non-`production` builds). A package whose tests reach one calls `testx.RunWithTempHomes` from `TestMain`.
- **`bun run dev` runs the one dev loop** (`scripts/dev.sh`): builds the phone app, `kira-backend` and
  `kira-app`, then starts the app. No hot reload: rerun after a change. Arguments go to `kira-app`.
- **The perf probes are opt-in and assert nothing.**
  `KIRA_GIT_PERF=1 go test -run 'TestGraphStreamPerf|TestG8PerfBaseline' ./apps/kira-space/internal/flows/gitflow/ -v`
  prints one `key=value` line per probe. No threshold assertion, deliberately: this container's
  numbers and a real Mac's aren't comparable, so a hard bound would be flaky in exactly the way
  it's meant to guard against. Record numbers in the commit message and, when they
  answer a stated budget, in `docs/PERF.md`.
- **Git contract fixtures have no version.** Regenerating needs no bump. `KIRA_CONTRACT=write` rewrites
  `graphChunkFrame.{bin,json}` with a random tmp path: `git checkout` them unless regenerating on purpose.
- **The FSEvents backend is `darwin && cgo`** (`internal/fswatch/backend_fsevents_darwin.go`), so a Linux run
  exercises the fsnotify backend only. The `internal/fswatch` contract suite runs fsnotify on Linux and both
  backends on the macOS CI job; only the darwin backend's own behaviour needs real hardware.
- **The scoped Go race run** for a git-chapter phase is the git packages in play plus
  `internal` itself for the layering test, not the whole tree — `git show bd0c224688d9:docs/v1.3/SPEC.md`'s own "Full
  verification scope" note fixes the list and the reason. The unscoped tree stays worth running
  occasionally as a backstop, not per phase.
- **A fresh worktree fails `go build ./...` (pre-push)** even after `bun install`: the Go build embeds
  `frontend/dist-mobile`. Run `sh scripts/prepare-worktree.sh` once per fresh worktree; it runs setup
  and builds the phone app. `scripts/prepare-dev-environment.sh` runs it together with the UI test,
  CodeGraph and rtk setup.

- **A fresh `git worktree` in this container can check out an orphaned "Initial commit" scaffold
  instead of the real branch tip.** Hit by 5 of P79's 6 fix batches. It is a provisioning race, not
  data loss — the affected worktree holds nothing of value, confirmed by `git status` and an
  ancestry check *before* any remediation. Recovery inside the isolated worktree is
  `git reset --hard`/`git merge --ff-only`/a fresh branch off the real tip; check what you actually
  have before choosing, and prefer stopping and reporting over self-remediating when the worktree
  might hold real work.
- **Rebasing this chapter's branch onto an advanced base needs `git rebase --rebase-merges`.** A
  plain `git rebase` flattens merge commits and replays every merged batch's individual commits
  linearly, reproducing spurious conflicts against content the branch's own merge commits already
  integrated. With `--rebase-merges` the same rebase replayed exactly one real conflict, once.
  State the shape that makes this apply (a feature branch that carries merge commits of its own),
  not just the flag.
- **Git discovery in a `-tags server` build** (`appboot/locator_server.go`) uses
  `gitclient.NewHostLocator`, which finds `git` on `PATH`. The darwin locator stays native-only. Set
  `git.path` via `SettingsService.Set` (`{"git":{"gitPath":"/usr/bin/git"}}`) or the `settings` row
  `git.path`; the default `""` fails `exec: no command` in ADE git calls.
- **The session's own auto-mode permission classifier blocks `git remote set-url`/`git remote add`
  outright, even against a disposable scratch repo built for a live check** (P129 Part 6's own
  `§6.1`) — flagged as a "Remote Repoint" regardless of intent. A live check that needs a
  GitHub-shaped `origin` to exercise a GitHub-gated code path (`githost/github`'s `ParseRemote`
  and `Claims`) cannot repoint an existing scratch remote to fake that shape in this environment; plan
  around it (seed the scratch repo with the right remote URL from the start, before it exists as a
  git remote at all) or fall back to reading the gate's own source plus its existing unit coverage,
  rather than spending a retry loop on the same denied action.

## Go — building and testing in this environment

- **No package under `internal/` or `apps/kira-space/internal/` needs a C compiler on Linux.** The
  cgo calls are darwin-only files behind a `darwin && cgo` build tag with a working
  `!darwin || !cgo` companion. `modernc.org/sqlite` stays cgo-free on every platform.
- **`GOOS=darwin` cross-compiles here only with `CGO_ENABLED=0`.** A pure-Go package builds and vets
  for `darwin/arm64` from this container (`GOOS=darwin GOARCH=arm64 CGO_ENABLED=0 go build ./…`); a
  cgo one cannot be built for darwin here at all, while a real macOS build is `CGO_ENABLED=1`. So a
  `darwin && cgo` file is compiled, vetted and tested only on a Mac (CI's macOS jobs or a human).
  Treat that as a design constraint: prefer a pure-Go implementation this container can build and
  test (`internal/startupfail` spawns `osascript` instead of a cgo shim for this reason).
- **A background process started in one shell invocation cannot be signalled from a later, separate
  one** — it still shows up in the later call's `ps aux` (the process table is shared) but the
  signal doesn't land, leaving an unreapable zombie squatting on its port for the rest of the
  session. Do everything — start, poll, test, kill — inside **one** invocation, polling a log file
  or a port in a loop instead of a fixed `sleep`, with a correspondingly long timeout. Relatedly,
  `export FOO=bar && long-command &` backgrounds the whole `&&` chain, so `FOO` never reaches the
  parent shell — put `export` on its own line.
- **This container's minimal init reaps slowly.** After killing a process group, its members can
  answer `kill(pid, 0)` as alive for a second or two: a reparented orphan becomes a zombie the
  moment it exits, and `kill(pid, 0)` succeeds against a zombie until something `wait()`s it.
  `internal/preconnect`'s and `internal/connections`' process-group-kill tests poll for `ESRCH` with
  a multi-second timeout for exactly this reason — don't tighten them based on a fast macOS run.

## Live agent runs in a sandbox

- **`claude -p` blocks a standalone `sleep N` and backgrounds it**, so the run ends `ended without
  finish_step`. A live-run step that must stay running prompts `until [ -f <flag> ]; do sleep 2; done`.
  Kill leftover `claude` TUI processes after a run.
- **An interactive `claude` runs here** (P237, 2.1.295). Under a temp `HOME` it needs `.claude.json`
  `{"hasCompletedOnboarding":true,"theme":"dark","projects":{"<cwd>":{"hasTrustDialogAccepted":true}}}`.
  Without `projects[cwd]` it stops at the folder-trust dialog. Auth comes from env, so a temp `HOME`
  still signs in. Hooks fire in the TUI as in `claude -p`. See "Real `claude` tests". A TUI `--add-dir`
  path outside trusted `projects` opens a blocking "Adding a new directory" dialog, so no SessionStart
  (CLI 2.1.330). Kira passes extra dirs as `permissions.additionalDirectories` instead. The suite seeds
  only cwd trust, on purpose: seeding add-dir trust would hide a regression.
  The suite unsets `CLAUDE_CODE_CHILD_SESSION` (inherited from a host Claude session it stops the TUI
  writing its transcript, so `--resume` finds nothing).
- **A fake `gh` or `claude` needs a `HOME` override** (P150). PTY login shells reorder `PATH`, so a prefix
  set in the server's env is lost. Point `HOME` at a dir whose `.bash_profile` prepends the fake bin dir,
  then confirm with `/proc/<pid>/cmdline`. Discovery uses `exec.LookPath` for `gh`.
- **Review smoke seeding** (P150): `code_repos.repo_id` is the repo path; copy sample workflows into
  `<home>/config/workflows`; task rows need `entry_step_id`. To patch git discovery without touching source,
  build with a `-overlay` JSON replacing the discovery file.
- **In harness scripts never `pkill -f` or `pgrep -f` a pattern that appears in your own command line**
  (e.g. `claude --session-id`): it kills the calling shell. Anchor it (`pgrep -f '^claude --session-id'`).

## Running the sidecar (`kira-backend`)

Build: `bun run setup` once, `bun run build:mobile`, then
`go build -tags server -o <dir>/kira-backend ./apps/kira-space/cmd/kira-backend/` (Linux needs the tag).
It serves only its parent over stdin and stdout (`docs/architecture/gpui-backend.md`): run by hand it prints a
`hello` frame and waits for one. Give it a temp `KIRA_SPACE_HOME`; a second instance on one home exits with an
error. Logs go to stderr and the home's log dir. Closing stdin ends it.

- The `kira-backend` sidecar integration tests (`tests/sidecar`) run on Linux only: the harness reads
  `/proc/<pid>/environ`, and the macOS sidecar ignores `KIRA_INSECURE_SECRETS` and uses the Keychain, which the temp home lacks.
- macOS without the Keychain: add `-tags kiratest` to the build above (opt-in, never default). The binary uses the
  insecure cipher, prints that credentials are NOT protected, and exits 2 unless `KIRA_TEST_SIDECAR=1`. Combined
  with `-tags production` it fails to compile (`internal/appboot/cipher_kiratest_production.go`), so no release ships it.
- A `kiratest` build also reads the options document `KIRA_TEST_OPTIONS` names (fields: `flowharness/wireapp/testopts`).
  `{"version":1,"phone":{"network":"loopback"}}` serves the phone page on a machine without a private network.
  Unset, the build behaves as the product does.

## Studio flow suites (P232)

- Go flows: `bun run test:flows`. Complete suite: `bun run test:flows:complete`
  (`KIRA_FLOW_COMPLETE=1 KIRA_FLOW_DOCKER=require`, 20 min timeout). No CI job runs the complete suite.
- Run `go test` with `CGO_ENABLED=1`.
- `dbmcpflow` `TestDbMcpEngine*` (P602) run one scenario per engine on the memoized `testsupport` containers, in the complete suite; SQLite runs without Docker, the rest skip without it. One engine: `KIRA_FLOW_COMPLETE=1 go test ./apps/kira-space/internal/flows/dbmcpflow -run 'TestDbMcpEngineTimeout/mysql'`. Scratch objects are `p602_<area>_<kind>`.
- Fake `claude` also plays `claude mcp list` (reads `$HOME/.claude.json`, records `mcp-list-<n>.args`) and, for `--setting-sources user`, finds tools on those servers within `--settings` `allowedMcpServers`. A test that changes the config sets `claude.SetMCPListTTL(0)`.
- Docker flows need a daemon; if `docker ps` fails, start one with
  `setsid nohup dockerd > /tmp/dockerd.log 2>&1 < /dev/null &`. Without one they skip, or fail under
  `KIRA_FLOW_DOCKER=require`. They pull `mirror.gcr.io/library/alpine:3.20`; labelled leftovers older
  than an hour are swept at the next run. The `not-installed` status class needs a host without `/var/run/docker.sock`
  (run it on a Mac with Docker stopped and no `~/.docker`).

## Contract fixtures (P249)

- Fixtures live in `apps/<app>/tests/contract/*.json`, written by Go flow tests and read by UI specs.
- Regenerate: `KIRA_CONTRACT=write go test -p 2 ./internal/flows/<pkg> -run <Test>` from the app
  dir, then rerun without the variable with `-count=2` to confirm stability. Write merges; delete
  stale keys by hand. Inspect the diff for secrets and machine paths.
- Run one UI half: `sh scripts/test-ui-gpui.sh <spec> -g "contract:"`.
- Biome ignores the directories; never hand-format them.
- Phone specs set `server.state.replies.{me,pair,expired,backlog,backlogItem}` from a contract. Studio
  specs push an engine `cache:stats` event with `pushCacheStats` (`tests/ui/studio/support/mockStream.ts`).
- A `bun run ... &` job dies with its tool call; start long suites with `setsid nohup`.
- Complete-gated flow tests that write contracts need `KIRA_FLOW_COMPLETE=1 KIRA_FLOW_DOCKER=require`.

## Recorded wire values (P963)

- `apps/kira-space-gpui/crates/kira-wire/testdata/recorded/*.json` holds one value per method, channel, host call and
  stream message, per direction. `kira-wire/tests/contract.rs` fails on a missing or stale one. `wirerecord` writes
  the Go block's and the doors' only; the other values are fixed data, edited by hand.
- Re-record: `KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord`. It runs the
  flow suites: 6 to 12 minutes. Container flows need a running Docker daemon.
- One method or a few: add `KIRA_WIRE_METHODS=Service.Method,…` (door calls too; `Door` is every door). `KIRA_WIRE_RAW=<dir>` keeps the reported values and
  `flows.log`. `KIRA_WIRE_RECORD=merge` with the same directory rebuilds the data without running flows.
- What no flow reaches with a filled value is a typed Go value in `cmd/wirerecord/samples_test.go`.
  Door values in `doors.json` are built from their Go types where no flow fills them.
- Then check: `sh scripts/cargo.sh test --locked --all-features -p kira-wire@0.0.0 --test contract` and
  `go test -tags server ./apps/kira-space/cmd/wirerecord`.
- Inspect the diff for secrets and machine paths.

## `az` fixtures (P423)

- Install for captures: `python3 -m venv /tmp/azenv && /tmp/azenv/bin/pip install azure-cli && AZURE_CONFIG_DIR=/tmp/azcfg /tmp/azenv/bin/az extension add --name azure-devops`. Keep `AZURE_CONFIG_DIR` in scratch.
- `githost/azure/testdata`: version, configure-list and stderr files are captured from real `az`. PR, policy and query JSON are hand-written from the documented shape and await confirmation against a real org (`testdata/README`). No org was reachable in the sandbox.
- Refresh PR JSON: `az repos pr list --org https://dev.azure.com/<org> --project <p> --repository <r> --detect false -o json`, then redact.
- Flow tests use `flowharness/fakeaz`; no test needs `az` installed.

## Kira Space flow suites (P231)

- Go flows: `bun run test:flows`. Complete suite: `bun run test:flows:complete`
  (`KIRA_FLOW_COMPLETE=1`, 20 min timeout).
- Wire harness: `go test ./apps/kira-space/internal/flowharness/wireapp`. It builds the backend once per test process.
  `KIRA_TEST_BACKEND` picks the program: unset or `go`, `empty` (refuses every call, so a test that still passes checks
  nothing), `split` (the Go backend with the block in its own program, `kira-data`), `reference`, or an absolute path. The harness passes `KIRA_TEST_SIDECAR=1` and `KIRA_TEST_OPTIONS` (the path of the
  options document) to it. `KIRA_WIRE_RAW=<dir>` keeps the wire values of a run, as for the recorder. A run of the
  whole package also fails on a `testseam` table row that never crossed the wire (the boot probe only with a Docker
  engine). Two backends run at once on their own homes: each takes a free DB MCP port.
- Reference (pinned old Go code): `git worktree add --detach ../reference $(cat scripts/reference-commit)`, then once
  `mkdir -p ../reference/apps/kira-space/frontend/dist-mobile && touch ../reference/apps/kira-space/frontend/dist-mobile/.keep`
  (embedded, untracked; no flow test reads it). Keep the tree otherwise unedited, without `node_modules`.
  Run with `KIRA_TEST_BACKEND=reference KIRA_REFERENCE_DIR=<its absolute path>`: backend and runner build from
  it, once per test process, and write nothing there.
- `split`: `ReadDB` and `RestartAfter` open `data.db` with `kira.db` attached as `core`; a test that means the core's
  rows of `secret_values`, `config_last_valid` or `runner_grants` names `core.`. Each test ends by checking the core wrote
  no row into the block's tables. The block's `cmd/kira-data` kill tests need `-tags kiratest`.
- Fake `claude`/`gh`: the test binary or `fakeclaude` symlinked as `claude`/`gh`. Scenario JSON
  path in `KIRA_FAKE_SCEN`, call records (`.args`, `.cwd`, `.prompt`) in `KIRA_FAKE_DIR`.
- Second code host: `wireapp.WithGitHost(fakehost.New())` registers an in-process `forge.test` host
  (merge requests) after GitHub. No CLI, no PATH. Azure registers in every harness through an in-process `fakeaz`; `WithAzure` seeds PRs and auth state, and the default harness has no az. Use `WithoutGh()` to prove no step reaches `gh`. It records reviews and comments (`SetAuthor`, `Reviews`, `Comments`) and refuses approving your own merge request.
  Flow: `flows/githostflow`; UI half
  `tests/ui/git-host-provider.spec.ts`.
- Harness `GitStream` (P479): `Request` calls the bound-method table (no wire envelope); `Stream` rides the `graphplane` pipe (`openPlane`, `ClosePlane`).
- Harness roots use a short `os.MkdirTemp("", "ksf")` path: unix-socket paths cap near 108 bytes.
- Many watchers per parallel test can hit the inotify limit; raise `fs.inotify.max_user_instances`.
- Run `go test` with `CGO_ENABLED=1`; lint with `PATH=$HOME/go/bin:$PATH`.
- Coverage gate (P236): `apps/<app>/internal/flows/coverage/` fails on a bound method with no flow call.
  Exempt one with a reason in `exempt.txt`.

## Core measurements and flow compare

- `bun run core:map [-json file]`: lines per area, what crosses each cut, app methods, tables, unit
  and flow tests. Type checks the whole backend, about 30 s. Its area table is
  `apps/kira-space/tools/coremap/areas.go`: a new package needs a line there.
- `bun run flows:compare [base]`: fails when a flow test, assertion, subtest or contract value of
  base is gone, a wait got longer, a skip appeared or a contract file changed. Base is where the
  chapter branched off `main`. Syntax only, no build. A check in a method of
  `flowharness/wireapp/shared.go`, called as `app.Name`, counts for the calling test. Excuse a change in
  `flows/compare-exempt.txt` (`package.Test: reason`).
- `bun run flows:compare empty <package>...`: runs the tests with `KIRA_TEST_BACKEND=empty`; each
  pass fails unless `flows/empty-exempt.txt` lists it, and so does a test that did not finish or a
  package that failed with no failing test. Each package gets 30 minutes.
- `bun run flows:compare pending <package>...`: runs the tests with `KIRA_TEST_BACKEND=rust` against
  `flows/pending-rust.txt` (`package.Test: Pnn what is missing`). Fails on an unlisted failure, a
  listed pass or unknown name, a skip the Go backend does not make, and a package that ran no test.

## Old homes

- `apps/kira-space/internal/flows/upgradeflow/testdata/homes/<tag>.tar.gz`: a home each released
  version wrote, about 52 KB each, invented data only. `upgradeflow` upgrades them.
- `bun run homes:make <tag>... | all` remakes them from the tag's sources (tags must be fetched).
  Refuses to start under 5 GB free, empties its own build cache under 6 GB free, removes it at the
  end. Peak about 2.1 GB; first tag about 2 min, each further one 25 to 90 s. Every run changes the
  bytes (new ids and times): commit only the homes meant to change.
- A new release adds its tag to `oldhome.Tags` and a seed that its sources compile
  (`tools/oldhomes/testdata/seed`), then runs `homes:make <tag>`.
- Count check on real data: quit Kira Space, `cp -R ~/.kira-space ~/kira-check`, then
  `bun run home:check ~/kira-check`. It upgrades a private copy of the databases and config, never
  starts the app, refuses the live or a held home, and exits 1 on an unexplained row. Its stdout
  holds table names and counts only, so it is safe to send (`bun` and `go` echo the folder path on
  stderr). `--details <file>` writes table, column and salted key hash locally. File steps the app
  runs at start are not covered. `--backend <kira-headless>` checks the Rust upgrade instead.
- `kira-headless upgrade --home <folder>` backs up and upgrades a home and exits, no backend
  started. Exit 0 done, 1 failed (stderr says why), 2 bad usage. `upgrade.stopAfter` in the
  `KIRA_TEST_OPTIONS` document (a step number, `backup-copied`, `backup` or `closed`) kills it after
  that point. `--data-home <folder>` gives the Go data program a home of its own.
- `go test -tags rustbackend ./apps/kira-space/internal/flows/upgradeflow -run '^TestCommand'`
  drives that command on the old homes; CI's `rust` job runs it.

## Test ledger

- `apps/kira-space/tools/coremap/ledger/<area>.txt`: one sorted row per Go unit test of code that
  moves to Rust, plus the `testdata` folders that move with it. Words: `port`, `ported <crate> <test>`,
  `covered <flow package>.<test>`, `drop <reason>`, `keep <reason>`. Format: `tools/coremap/ledger.go`.
- `bun run tests:ledger` (in `lint:rules`) fails on a test without a row, a stale row, an unknown
  phase or word, a gone flow or Rust test, a Rust test that is ignored or no test, a `keep` row for a
  package that does not stay (`areas.Stays`), or a `testdata` folder without a row. An open `port`
  row may outlive its Go package, or in a mixed folder the last file of its area: the reference keeps
  the test.
- A new, renamed or deleted unit test changes its row in the same commit.
- `-phase P1028` also fails on open rows of that phase: run it before the row is marked Done.
  `-package <folder>` prints a package's rows: run it before the package is deleted.

## Kira runner (P842)

- Build here: `CGO_ENABLED=0 go build -o "$TMPDIR/kira-runner" ./apps/kira-space/cmd/kira-runner`.
- Run by hand: `kira-runner daemon --state <dir>` or `kira-runner --stdio --state <dir>` (starts the daemon). Log: `<dir>/runner.log`.
- Fault suite (`internal/runner/runnertest`): `go test -race ./internal/runner/...` runs it with the 32 fixed seeds (`-short`: 6). Replay one failure with the command it prints: `KIRA_CHAOS_SEED=<n> go test ./internal/runner/... -run '^<Test>$'`. Soak: `KIRA_RUNNER_SOAK=10m go test -race -run '^TestRunnerSoak$' -timeout 30m ./internal/runner/runnertest` (default 4 s). Fuzz: `go test -fuzz FuzzSessionModel -fuzztime 10m ./internal/runner/runnertest`; `FuzzFrameDecode` and `FuzzHandshake` in `proto`, `FuzzJournalRecover` in `journal`.
- Rust suite (`kira-runner-testkit`; needs Go, which builds the runner it drives): `sh scripts/cargo.sh test -p kira-runner-testkit` runs it with 32 fixed seeds (`KIRA_CHAOS_SHORT=1`: 6). One seed: `KIRA_CHAOS_SEED=<n> sh scripts/cargo.sh test -p kira-runner-testkit <test>`, the command a failure prints. Soak: `KIRA_RUNNER_SOAK=10m sh scripts/cargo.sh test -p kira-runner-testkit --test soak` (default 4 s). Model, long run: `PROPTEST_CASES=<n> sh scripts/cargo.sh test -p kira-runner-testkit --test desk model::`. Against the reference's runner: `KIRA_REFERENCE_DIR=<absolute path of the reference worktree>`.
- Inspect and stop by hand: `kira-runner list` and `kira-runner stop [--home <dir>]` (default home `<KiraSpaceHome>/runner`).
- Tests: `go test -race ./internal/runner/...`. Darwin check without a Mac: `GOOS=darwin CGO_ENABLED=0 go vet ./internal/runner/... ./apps/kira-space/cmd/kira-runner`. Peer-cred and socket-path behaviour on macOS is owner-run (plan 6.3).
- Docker host suites (`apps/kira-space/internal/hosts/dockerhost`): start `dockerd` by hand (Docker section). General: `KIRA_FLOW_DOCKER=require go test -race ./apps/kira-space/internal/hosts/dockerhost/`. Complete adds `KIRA_FLOW_COMPLETE=1` (`-run TestComplete`). The sandbox proxy CA is not in images: a full `kira-dev` build (curl) and `apk add` fail here, so no test builds `kira-dev` or installs from alpine; add the CA to build it by hand.

## Real `claude` tests

Opt-in tests that run the real `claude` CLI and spend tokens. Never in CI, hooks or `check:phase`.

- Own Go module: `apps/kira-space/tests/claude/` (Studio's tests merged in at P537). Opt-in by absence:
  `go test ./...`, `lint:go`, CI and hooks stop at the nested `go.mod`; `check:phase` lints a changed nested module
  by `cd`-ing into it (`nested_go_mods` in `scripts/hook-scope.sh`), never tests it. No build tag, no env flag. Never add
  a root `go.work`: workspace mode pulls the modules into `./...`. After a Go bump run
  `go mod tidy` in the module.
- Run: `bun run test:claude` (whole module) or `test:claude:db` (DB MCP, exec, proof, smart-script rows). Narrow with `go test` flags
  appended: `bun run test:claude -run 'TestAdeSession|TestAdeOrchestrator'`.
- Compile check without spending: `bun run lint:claude` (golangci-lint in the module).
- Needs an authenticated `claude` on `PATH`. Tests run on Sonnet: `claudeModel`, set once in `helpers_test.go` (`--model`, `ANTHROPIC_MODEL` for
  app-built launches; check-conventions N24 forbids any other model literal in the module), a temp `HOME`, one-sentence prompts and caps: `--max-budget-usd 0.30` per `claude -p`, 0.50 USD per headless test, 0.30 USD preflight (a fully cold turn costs 0.15 USD: 1h cache writes). A package preflight
  skips, not fails, when `claude` is missing or `claude -p` cannot run under the temp `HOME`.
- Meant to run on this machine, cloud containers included. Auth comes from session env, not a credentials file.
  Tests drive the built backend, which inherits only `TMPDIR`, `LANG`, `LC_ALL`, `USER`, `LOGNAME` and `SHELL`.
  `passedEnv` (`helpers_test.go`) adds, by name: `ANTHROPIC_*`, `CLAUDE_*`, `*_PROXY`, `*_proxy`,
  `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, `SSL_CERT_DIR`, and sets `ANTHROPIC_MODEL`. Never
  `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_REMOTE_SESSION_ID`, `CLAUDECODE` or `CLAUDE_CODE_CHILD_SESSION`.
  Check auth with the probe, run outside the repo (its project context costs more): `claude -p "reply with: ok" --model sonnet --max-budget-usd 0.2`. Output `ok` means
  logged in. Never read, print or look for credential files or tokens. No `~/.claude/.credentials.json` and no
  `ANTHROPIC_API_KEY` means nothing.
- A preflight skip is not a pass. On skip, run the probe and investigate. Report skips as "skipped", never "passed".
  "Not run: no login" is valid only after the probe itself fails; quote the probe's error line in the report.
- Rule: after changing code in an area below, run that row before calling the change done. Append `-count=1`: `go test` caches a passing run and prints the old spend.
- Exec text bench (P798): `KIRA_EXEC_BENCH_OUT=<scratch>/x.md bun run test:claude:exec` runs 13 tasks (`S1` to `S13`: kubectl, docker, gh, curl, denial, review) through the exec tool, 3 reps, Sonnet, and tabulates first-try validity, refusal recovery, effect, `outsideSubset` misuse and argument use. About 0.062 USD a run, 0.81 USD a rep, 2.4 USD a round (2026-12-13: 39 runs, 38 ok). Knobs: `KIRA_EXEC_BENCH_REPS`, `KIRA_EXEC_BENCH_BUDGET` (USD guard, default 2.8), `KIRA_EXEC_BENCH_ONLY=S3,S12`, `KIRA_EXEC_BENCH_DUMP=<scratch dir>` (keeps each stream; never commit). Never fails on agent metrics. `OUT` is required, never under `docs/`.
- Agent trial (P891): `bun run test:claude:trial` has a real orchestrator on Sonnet work one task (playbook pick, steps, a worktree, a spawned agent, messages, an exec push) through the built backend, TUI sessions, `KIRA_TRIAL=run` gate (a whole-module run skips it). Writes `calls.jsonl` (every tool call of every session joined to Kira's op row) and `trial.md` (tokens, calls per action, refusals, repeats, checklist misses, permission dialogs, gate answers, hand edits, op and timeline mismatches) to `KIRA_TRIAL_OUT` (default `<tmp>/kira-agent-trial/<stamp>`, never under `docs/`). Knobs: `KIRA_TRIAL_MODEL` (comparison runs), `KIRA_TRIAL_TOKENS` (cap over all session transcripts, input plus cache plus output; default 2,120,000, 0 is none; a cap or the 15 min wall ends the run, not a failure), `KIRA_TRIAL_DUMP=<scratch dir>` (copies transcripts; never commit). Assertions cover Kira only. TUI sessions report no USD to Kira: measured 2026-12-13 (CLI 2.1.330, Sonnet) 0.8 to 0.86 million orchestrator tokens (cache reads included) and 0.23 to 0.24 USD for the orchestrator; with the spawned agent (2026-12-13 run 4) 1.43 million tokens and 0.41 USD, 1 refused spawn (a capitalised name; the refusal now offers the valid slug and the retry passed), read from the transcript `cost-state` line. The report prints both per session. Free check of the report builder: `-run TestAgentTrialReportServes`.
- Resume rows (P279, CLI 2.1.296): a held `hold.sh` Bash call, app restart, Resume. Prompts say the call is safe to rerun and to inspect nothing first; the model otherwise runs `ps`/`ls`, gets denied (no approval surface) and stops as blocked. The CLI's "interrupted" `tool_result` is not in the run log; the check is the shared Claude session id. Hand probe recipe: temp `HOME` with an onboarding-done `.claude.json`, parent `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_REMOTE_SESSION_ID`, `CLAUDECODE` unset, SIGKILL the child's process group mid tool call, then `claude -p --resume <id>`.
- Agent config import and export (P454): `internal/agentport/**` or `internal/harness/claude/mcpinstall/**` changed: `bun run test:claude -count=1 -run 'TestAgentPortClaude|TestRealClaudeSettingsUntouched'`, plus Studio `TestDbMcpInstallRegisters` (shared `register`). No model call; real `claude mcp add-json`, `mcp list` and a temp `HOME`.
- P444 (CLI 2.1.316): `TestSmartScriptRun/user_MCP_server_loads_through_claude` (hermetic off) runs real `claude mcp list` plus one Sonnet run, 0.005 USD. Studio `app_MCP_server_loads_through_claude` is the hermetic case.
- Hermetic launches (P455): `internal/harness/**`, `internal/agentcfg/servers.go`, `apps/*/internal/ade/launches.go`, `internal/scriptruns/**`: `bun run test:claude -run 'TestHermeticSession|TestAgentSettingsClaude|TestRealClaudeSettingsUntouched|TestSmartScriptRun|TestTerminalAgentHooks' -count=1` and `bun run test:claude:db -run TestSmartScriptRun -count=1`. `TestHermeticSession` runs two Sonnet TUI sessions (hermetic, control with hermetic off) and reads each reply from the transcript, about 10 s.
- Resumed tool schema (P713, CLI 2.1.330): the CLI saves a deferred MCP tool's schema at its first `ToolSearch` load (transcript attachment `deferred_tools_record`) and `--resume` replays it, even after another `ToolSearch`. Hand probe: stdio MCP server, one tool `act`, description `Version code <NONCE>`, enum from env. Run 1 `--session-id <uuid>` loads it (`ToolSearch select:mcp__probe__act`) and calls it. Run 2 `--resume <uuid>` with a new nonce and longer enum, prompt "Do not call any tool. Quote the description of mcp__probe__act and its action enum.": the first nonce and enum come back. Use `--strict-mcp-config`, `--allowedTools mcp__probe__act`, `--model sonnet`, `--max-budget-usd 0.30`, parent session ids unset. Never route `ANTHROPIC_BASE_URL` through a logging proxy: it reads auth headers.
- Claude CLI upgrade: a TUI test stuck with `saw []` ("no SessionStart hook event") means a new start dialog blocks the TUI. Dump the PTY output (`appevent.ChannelTerminal` events) to see it.
- Spend, measured on 2026-12-13 (CLI 2.1.330, Sonnet): whole module `bun run test:claude` 1.4 USD of `claude -p` results (TUI sessions not counted) and about 7.5 min; `test:claude:db` (DB MCP, exec, proof, Studio tasks, smart scripts) 1.1 USD, 160 s; the rest (ADE TUI rows, hooks, settings, hermetic, sandbox, resume) 0.3 USD; exec bench 2.4 USD, 3 min. A fully cold first turn costs 0.15 USD, so run the preflight cap at 0.30. Details bench round not rerun. The run prints its measured `claude -p` spend.

| Changed area (paths) | Command |
|---|---|
| Hook injection, shim, listener: `internal/harness/claude/hooks/**`, `internal/harness/settings.go`, `apps/kira-space/internal/ade/tracker.go`, `internal/terminal/bound.go` | `bun run test:claude -run 'TestTerminalAgentHooks\|TestHookPayloadContract\|TestShimInertForPlainClaude\|TestHookBackgroundTasks\|TestAdeMailboxDelivery\|TestStopGate\|TestAgentUsageStatusLine'` (`TestAgentUsageStatusLine` checks the status line payload feeds usage and needs a login with subscription rate-limit windows, else it fails; `TestStopGate` answers a Stop with a block reason and checks the agent acts on it; `TestAdeMailboxDelivery` checks a message pasted at a turn end and one folded into a launch both reach `delivered` through the prompt receipt) |
| Claude config isolation and agent settings: anything that composes a `claude` argv or env (`internal/harness/claude/**`), `internal/agentcfg/**`, `apps/kira-space/internal/appwire/wire.go` | `bun run test:claude -run 'TestHermeticSession\|TestAgentSettingsClaude\|TestRealClaudeSettingsUntouched\|TestCompactReminder' -count=1` (about 65 s, under a cent of `claude -p` beyond the preflight; `TestCompactReminder` runs one session with `/compact` against the hook listener and checks the answered `SessionStart:compact` text comes back) |
| ADE sessions: `apps/kira-space/internal/{ade,adeflow}/**, internal/agentmcp/**, internal/mcpcall/**, internal/harness/claude/headless.go` | `bun run test:claude -run 'TestAdeSession\|TestAdeSessionBrief\|TestAdeStartTask\|TestAdeKiraRequest\|TestAdeSandbox\|TestAdeSandboxReadOnly\|TestAdeGitExec\|TestAdeMergePrompt\|TestAdeOrchestrator\|TestAdeAgentSpawn\|TestAdeOrchestratorRestart\|TestAdeTimelineActions\|TestAdeStopGate\|TestAdeSyncReminder'` (`TestAdeSessionBrief` starts an orchestrator with no prompt, checks no turn runs for 10 s, then asks for the task folder before and after `/clear`; `TestAdeAgentSpawn` has the orchestrator `agent.spawn` a helper in its own worktree (no target given) at low effort, whose `note.add` lands as its own handover and names the task folder its brief gave, then read its last message with `agent.read`; `TestAdeKiraRequest` asks the orchestrator to rebase through `AskOrchestrator` (the test presses Enter on the permission dialogs the TUI raises); `TestAdeOrchestratorRestart` kills the orchestrator's CLI and checks the restart event and the brief; `TestAdeGitExec` also pushes through exec git and checks no approval card rises; `TestAdeStartTask` starts a task's orchestrator with a repo and no branch and checks it makes its own branch with `git worktree add` in Bash; `TestAdeOrchestrator` drives a task's TUI orchestrator (`create_task`, then `steps.set`, `step.enter`, `step.finish`), then marks the child done and waits for the idle parent to answer; `TestAdeTimelineActions` drives the timeline actions, `message.send` to the parent task included, from a TUI session and a spawned step session's `steps.set` substeps) `TestAdeStopGate` stops a step session with its step open and checks the finish reaches the orchestrator as one forwarded message; `TestAdeSyncReminder` stops the orchestrator after an undecided step finish reached it and checks it decides the step. |
| Agent sandbox: `internal/agentsandbox/**`, `apps/kira-space/internal/ade/sandbox_tui.go` | `bun run test:claude -run 'TestAdeSandbox\|TestAdeSandboxReadOnly\|TestAdeSandboxNetwork' -count=1` (the owner's task sandbox set through `UpdateTask`; `TestAdeSandboxNetwork` sets an allowlist, has the agent curl a listed and an unlisted host, add a worktree under the task folder, commit and remove it; the denial and worktree asserts run on macOS only). Linux checks the second layer (flags, note, `enforced 0`); the macOS half is in the Mac checklist below. |
| Orchestrator tools, task flow: `internal/agentmcp/**`, `apps/kira-space/internal/ade/**` (as a probe after prompt or tool-shape changes) | `bun run test:claude:trial` (opt-in, spends tokens; read `trial.md`) |
| Details on disk benchmark (P643): `internal/taskfiles/**`, the Space tools of `internal/agentmcp/**`, `tests/claude/details_bench_test.go`, `tests/claude/testdata/details-bench/**` | Free harness check: `bun run test:claude -run TestDetailsBenchFrozenServes`. Round: `KIRA_BENCH_OUT=/tmp/bench.md KIRA_BENCH_FLOWS=F4,F5,F6,F1 KIRA_BENCH_BUDGET=2.2 KIRA_BENCH_DUMP=<scratch dir> bun run test:claude:details` (flows F1 to F6; sonnet, 3 reps per flow and arm, `KIRA_BENCH_BUDGET` caps the round, `KIRA_BENCH_DUMP` keeps each run's transcript). 24 runs cost about 1.9 USD (P714: 1.89); the guard reserves the dearest run seen, and the 0.5 USD cap for the first, so the 1.5 default stops near 18 runs, 2 reps per cell, too few for a verdict. A gated round needs the dumps (an inconclusive verdict gets an Opus review of them); never commit them. Arm R (the real `agentmcp.Server`) went with the run engine (P889): only arm T is registered, so a round has no R-over-T gate until an arm R returns. F5 and F6 prompts of both arms end with a finish clause and both oracles need a done finish (arm T finishes like a real step); 12 runs of F5 and F6 cost about 0.93 USD, guard 1.2. The report gates R over T per flow: cost 1.2 (F1 1.35, F6 1.40, P714 recalibration), context 1.05 on F1 to F4, 1.0 on F5, 1.08 on F6 (`benchCostBound`, `benchCtxBound`). `KIRA_BENCH_OUT` is required, never a path under `docs/`. Arm T serves the frozen `tools-baseline.json`. Fixtures seed through `SyncTaskFiles`; prompts name no submit call: Kira applies saves and the finish flush files the rest (P695, P703). Opt-in, never in hooks or CI. |
| Smart scripts: `internal/{agentmcp,mcpcall,scriptruns,scripts}/**` (incl. `scheduler.go`, `confirm.go`), `internal/harness/claude/headless.go`, `apps/kira-space/internal/ade/automation.go` | `bun run test:claude -run 'TestSmartScriptRun\|TestSmartScriptResume'` and `bun run test:claude:db -run TestSmartScriptRun` |
| DB MCP: `apps/kira-space/internal/dbmcp/**`, `apps/kira-space/internal/execcmd/**`, `apps/kira-space/internal/bridge/dbmcp.go`, `apps/kira-space/internal/proof/**`, `apps/kira-space/internal/bridge/proof.go` | `bun run test:claude:db` (`TestExecKubectlThroughClaude` covers kubectl through exec with the fake kubectl persona, P773; `TestStudioMcpTasksThroughClaude` covers the lean tool surface, P733; `TestExecKeptChainThroughClaude` covers keep then `{{secret.name}}`, `TestExecKubectlThroughClaudeReviewWithheld` a withheld kubectl result, P773; `TestDbMcpKeptChainThroughClaude` covers `run_query` `select`, `keep` and `params` schemas and a chain by name, P686, P803; `TestDbMcpConfirmThroughClaude` covers the `confirm` arg raising a prompt for an allowed read, P742), `TestDbMcpPrepareThroughClaude` covers `prepare` returning `prepared`, no `run_query` and the text held for the window, P860). After exec text changes also run `bun run test:claude:exec` |
| Prompt registry, store, templates: `internal/llmprompts/**` (after a default rewrite run the whole row; regenerate goldens with `go test ./internal/llmprompts -run TestGolden -update` and contracts with `KIRA_CONTRACT=write`) | ADE, smart scripts and DB MCP rows above (after exec text changes also `bun run test:claude:exec`): `test:claude -run 'TestAdeSession\|TestAdeKiraRequest\|TestAdeOrchestrator\|TestAdeSandbox\|TestSmartScriptRun\|TestSmartScriptResume'` and `bun run test:claude:db` |
| Agent context: `internal/agentctx/**`, `ContextFile` in `internal/harness/claude/{interactive,headless}.go`, `apps/kira-space/internal/ade/tracker.go`, `internal/scriptruns/{smart_run,resume}.go` | `bun run test:claude -run TestAgentContextHeadless -count=1` (one Sonnet smart run, about 3 s, under a cent) |
| Any other `internal/harness/**` change | `bun run test:claude` |
| Claude CLI upgrade | `bun run test:claude` |

Sandbox notes:

- Inside an agent session the child `claude` reuses the parent's session id. The suite unsets
  `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_REMOTE_SESSION_ID` and `CLAUDECODE`; the preflight asserts the ids differ.
- The TUI tests seed `$HOME/.claude.json` with onboarding done and `projects[cwd]` trust (see "Live agent runs in a sandbox").
- The Space suite replaces the harness's fake `claude` with a wrapper script in `BinDir`: it copies stdout of
  `claude -p` runs to a file (the app's run log drops the cost) and execs the real binary otherwise.
- Studio's harness fakes the `claude` MCP installer. `TestDbMcpInstallRegisters` forwards the arguments the
  fake records to the real `mcpinstall` installer.
- `~/.claude.json` is not compared in the settings test: the CLI rewrites it on every run (P233 A13).

## OpenCode (P449, P452 to P456)

Flow tests run a fake `opencode` (`fakeagent` persona, `wireapp.WithOpenCode()`); no real OpenCode test exists, since no model key is available here. The facts in `internal/harness/opencode/facts.go` come from the installed CLI (1.19.5) through the no-model probes below.

- Install, in a scratch dir outside the repo: `npm init -y && npm i --ignore-scripts opencode-ai`. It installs the launcher plus a platform package such as `opencode-linux-x64`. Run `node_modules/opencode-linux-x64/bin/opencode` directly; the launcher refuses without postinstall under `--ignore-scripts`. The orchestrating session keeps a copy at `<scratchpad>/oc/node_modules/opencode-linux-x64/bin/opencode` (1.19.5) between phases. Set `OC=<that path>`.
- The Claude Code auto-mode classifier blocks a subagent told to install an external package, and a probe that runs a model prompt. Run the install and the stub provider recipe from the orchestrating session or have the user approve.
- Probe hygiene: `export HOME=$(mktemp -d)`; use a temp cwd with `git init -q`; never point `HOME` at a real home. `debug config` and `run` rewrite the user `opencode.json` (insert `$schema`) and create `package.json`, `package-lock.json` and `node_modules` in a config folder (Q-P454-OC6). A config folder whose `opencode.json` lists a `plugin` makes the first `debug config` run an npm install there. It took over 60 s in one run (P-456-1, observed once).
- No model key needed: `--help`, `--version`, `session list --format json` (expect `[]`), `debug config`, `debug paths`, `debug agent build`, `debug skill` (lists skills, H-OC3), `mcp list`, `mcp add --help`, and `strings <bin> | grep -oE 'OPENCODE_[A-Z_]+'` for env names. `find $HOME/.local/share/opencode -maxdepth 2` shows the data folder (`log/`, `snapshot/`, `repos/`, `opencode.db`); auth lives there (H-OC5). `OPENCODE_CONFIG=c.json opencode debug config` shows how a config merges and masks header values. `OPENCODE_PERMISSION='{...}' opencode debug config` shows the permission merge.
- `run` reads the prompt from stdin when it is not a terminal: always pipe it (`echo hi | opencode run --format json`). A positional message with no stdin hangs.
- Config layering (verified on 1.19.5):
  - `OPENCODE_CONFIG`, `OPENCODE_CONFIG_CONTENT` and `OPENCODE_PERMISSION` layer over user config. They never hide it.
  - `OPENCODE_CONFIG_DIR` adds a config folder. The user `opencode.json` still loads (P-456-1: user `model` and `mcp` plus the folder's `mcp` all appear in `debug config`). With it set, the global `AGENTS.md` did not reach a stub request (Q-P454-OC7).
  - The `OPENCODE_CONFIG_CONTENT` text is substituted: `{env:HOME}` expands (Q-OC7).
- Hermetic redirect recipe, the shell form of `opencode.Isolate`:

  ```sh
  ISO=$(mktemp -d)/xdg; mkdir -p "$ISO"
  for e in "$HOME/.config"/* "$HOME/.config"/.[!.]*; do
    [ -e "$e" ] && [ "$(basename "$e")" != opencode ] && ln -s "$e" "$ISO/"
  done
  env XDG_CONFIG_HOME="$ISO" OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1 "$OC" debug config
  ```

  Expect no user `model`, `mcp` or `plugin`, and the project `opencode.json` `mcp` kept (H-OC1). The data folder and login stay unchanged. Opt-in check: `KIRA_OPENCODE_BIN=$OC go test ./internal/harness/opencode -run TestHermeticDebugConfig -count=1` (hermetic probes H-OC1 to H-OC5, orchestrator-run, results in `facts.go`).
- `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT` facts (H-OC4, stub model). Markers: C `~/.claude/CLAUDE.md`, G global `AGENTS.md`, P project `AGENTS.md`, K Kira `instructions` file.
  - Baseline: G, P, K arrive; C does not (a global `AGENTS.md` wins over `~/.claude/CLAUDE.md`).
  - Redirect alone: C, P, K (C fills in once G is gone).
  - Redirect plus `_PROMPT=1`: P, K. This is the hermetic set.
  - `_PROMPT=1` alone: G, P, K.
  - Project `CLAUDE.md` only, redirect plus `_PROMPT=1`: K only. The name also drops a project `CLAUDE.md`.
  - `OPENCODE_DISABLE_CLAUDE_CODE=1` drops project `.claude/` too, so Kira uses it only for runs without project config. `OPENCODE_DISABLE_CLAUDE_CODE_SKILLS=1` drops user and project `.claude/skills`. `OPENCODE_DISABLE_EXTERNAL_SKILLS=1` also drops `~/.agents/skills` (H-OC3).
- Stub provider recipe (what reaches the model, no key). Used for Q-OC4, Q-P454-OC7 and H-OC4. Save as `stub.py`:

  ```python
  import http.server, json, sys
  LOG = sys.argv[1]
  class H(http.server.BaseHTTPRequestHandler):
      def do_POST(s):
          b = s.rfile.read(int(s.headers['content-length']))
          open(LOG, 'ab').write(b + b'\n====\n')
          s.send_response(200); s.send_header('content-type', 'text/event-stream'); s.end_headers()
          for d in [{"id": "1", "object": "chat.completion.chunk", "model": "m",
                     "choices": [{"index": 0, "delta": {"role": "assistant", "content": "ok"}}]},
                    {"id": "1", "object": "chat.completion.chunk", "model": "m",
                     "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}]:
              s.wfile.write(b'data: ' + json.dumps(d).encode() + b'\n\n')
          s.wfile.write(b'data: [DONE]\n\n')
      def log_message(*a): pass
  http.server.HTTPServer(('127.0.0.1', 8787), H).serve_forever()
  ```

  Run `python3 -I stub.py stub.log &`. In the project `opencode.json` (not the user one: a hermetic probe redirects that away) put `{"provider":{"stub":{"npm":"@ai-sdk/openai-compatible","options":{"baseURL":"http://127.0.0.1:8787/v1","apiKey":"x"},"models":{"m":{}}}}}`. Then `echo hi | $OC run -m stub/m --format json` and grep `stub.log` for markers. The stub answers every POST the same, title requests included. Kill it after. Orchestrator runs saw it work offline on the local stub; the first run fetches provider and plugin packages through npm, which can be slow. Whether it works with no network at all is unconfirmed.
- Need a model key (still unverified, see Known open items): the `run --format json` tool and cost events (`step_start`, `text`, `step_finish` verified), the error for `-s <unknown id>`, plugin event names (`/tmp/kp.js` writing each event to a file, loaded through `OPENCODE_CONFIG_DIR` (a dir whose `opencode.json` lists the plugin; verified to load)), the MCP tool permission key, and whether a TUI session appears in `session list` before its first prompt.

## Duplication ratchet — `scripts/dedup/`

Config beside the scripts: `exemptions.json`, `baseline.json`. `families.ts` holds the guard
families; they match Go, TypeScript and Rust. A metric or family without `baseline.json` entry counts as 0.

- Primitives: `bun run dup:primitives` prints the guarded UI, convention and library primitives for
  a reuse search; generated, never committed. The curated seam table is
  `docs/architecture/primitives.md`.
- Ratchet: `bun run lint:dup` measures in about 5s warm (jscpd and dupl run in parallel). It
  needs `go` on PATH. A dedupe phase that lowers a metric runs `bun run lint:dup --update` and
  commits `baseline.json`; `--update` refuses a raise. Exempt paths: `exemptions.json`, kind
  `path`.

## `lint:all`: parallel members and stamps

`bun run lint:all` (`scripts/lint-all.ts`) runs biome, `lint:rules`, `lint:go`, `lint:dead`, `lint:dead:go`,
`lint:cycles` and `lint:licenses` at once, at most 3 together (`KIRA_LINT_JOBS`). Each member's output prints under
its own header when it ends, then a summary with duration and result. Every member runs to the end; any red gives a
non-zero exit.

A member whose inputs are unchanged since its last green run is skipped, with a printed line. A stamp is a hash of the
tracked and untracked-unignored files the member can read, its command and the install (lockfile, Bun version); the receipt is one file per digest
in `<git common dir>/kira-stamps/<member>/` (`KIRA_STAMP_DIR` moves it), shared by every worktree, and is written after a green run only when the run left the inputs unchanged. A red run leaves `<digest>.log`; receipts older than 14 days go. Git-ignored inputs (`frontend/bindings`, `dist`, `dist-mobile`) are hashed by content for the members that read them. A red member keeps its old
stamp. `lint:all:full`, `--full`, `KIRA_LINT_FULL=1` and any `CI` run every member and write no stamps. Phase freezes
and heavy batches (H1 to H6) use the full mode. The pre-push hook and `bun run check:phase` run under stamps too:
fixed members through `lint-all.ts` and `lint-rules.ts`, scoped commands (nested golangci, `go test`, typecheck,
`lint:dup`, `rust-check`) through `scripts/stamped.ts`, whose command string is part of the digest, so a scoped run
never stands for a wider one.

Hooks are light. Pre-commit: rustfmt of touched crates, gofmt of staged files and `biome check --staged` (all files
when config changed). Pre-push, over the pushed range: rustfmt, gofmt of changed files, `go build`, typecheck of each
touched project and `cargo check --all-targets --all-features` of touched crates and dependents
(`rust-check.sh --check`), plus `biome check` when config changed. Pre-push refuses a dirty tree or a pushed commit that
is not HEAD.

`bun run check:phase [base]` (`scripts/phase-check.sh`) runs what the hooks leave out, at each phase end: every
`lint:rules` member, `lint:go`, `lint:dead`, `lint:dead:go`, `lint:cycles`, `lint:licenses`, `lint:dup`, golangci-lint of changed
nested modules, `go test` of changed packages (not the container ones) and `rust-check` of touched crates
(`--generated` when only Go or `.fbs` files changed). `base` is the phase's start commit; default is the merge base with
`origin/main`. It needs what the hooks need (`scripts/prepare-worktree.sh`) and compiles, so run it through
`build-gate.sh batch` when other writers build.

`bun run lint:rules` (`scripts/lint-rules.ts`) is stamped like `lint:all` (shared `scripts/lintStamp.ts`); a stamp also
hashes the index blob of each file, so a staged edit always reruns its members. `KIRA_LINT_FULL=1` or `--full` skips every
stamp.

## Codebase checks: `scripts/checks/` (P838)

Each check is one `bun run` script over the whole tree. All share `scripts/checks/ratchet.ts`:
lower-only baseline in `scripts/checks/baselines/<check>.json`, a key missing from it counts as 0
(a new violation fails at once), `--update` writes only lowered values and refuses a raise.
`lint:dup` uses the same core.

- `lint:skips`: hard-fail forms (`.only`, `.fixme`, `.todo`, `xit`/`fit`, `test.skip('title', fn)`);
  ratchets runtime skips (`test.skip(cond)`, Go `t.Skip*`) and TODO/FIXME/XXX/HACK per file. In
  `lint:rules` (`check:phase`, PR CI). 0.4s.
- `lint:deps`: dependency-cruiser 18.9.0, rules in `.dependency-cruiser.json` (replaced Biome's 12
  `noRestrictedImports` overrides: path-resolved, so aliases and `.vue` count). One `cruise()` per
  tsconfig (web, mobile, site), key `<rule>:<from>-><to>`. Also bans DB drivers and Node core in
  the renderer and runtime binding imports outside `bridge/` seams; an unresolvable import fails.
  In `lint:rules` (`check:phase`, PR CI). About 4.5s.
- `lint:cycles`: same wrapper, rule `no-circular` ignoring type-only edges, plus the tests and
  scripts tsconfig. Key is the cycle, rotated to its smallest module. The generated shadcn-vue
  `components/ui/*` barrel cycles are exempt by rule. Pre-push when TS or Vue changed; PR CI;
  `lint:all`. About 6s.
- Go boundaries: `depguard` rules in `.golangci.yml` (DB drivers outside `internal/adapters` and
  `internal/sqlitex`; `gitprepare` imports no app package), non-test files only. They run with
  `lint:go`.
- `lint:dead:go`: `deadcode -test` per Go module, linux and darwin (`-tags purego`), a function must
  be dead on both. Pre-push when `.go` changed; PR CI. About 50s here, passes run in sequence
  (parallel passes ran out of memory).
- `audit:go`: `govulncheck` (a `go tool` in `go.mod`), ratchets called findings only. Needs
  network (`vuln.go.dev`). PR CI and on demand, never in hooks. About 66s here.
- `audit:js`: `bun audit --json` over `bun.lock`; fails on high and critical, moderate and low print as `report:` lines. Needs network (npm advisory
  endpoint). PR CI and on demand. 0.2s. A new advisory fails with no code change.
- `bun run audit` runs both audits.
- `lint:licenses`: Rust (`cargo metadata`), Go (`go-licenses` v2.0.1 per module and OS pass, test deps included; installed
  by `scripts/install-go-licenses.sh`) and JS (reader over every real `node_modules` directory,
  `spdx-expression-parse` for `OR`/`AND`), classified by `scripts/checks/licensePolicy.json`
  (`allow`, `deny`, `review`, per-package `packages` overrides). Every direct dependency needs a
  `direct` entry, so a new one forces a product-tier review (community edition, gated feature).
  Offline. No git hook runs it: `check:phase`, PR CI and `lint:all` do.
- Go PATH quirk: `/usr/local/go` is older than the module's toolchain. `GOTOOLCHAIN=auto` switches
  `go` itself, but go/packages tools then type-check with the PATH `go` and fail. `gotool.ts`
  puts `$(go env GOROOT)/bin` first on PATH for every spawn.
- A foreign `GOOS` cannot exec a tool built for it, so `gotool.ts` builds each tool once for the
  host and runs that binary with `GOOS=darwin`.
- Darwin pass approximates macOS: `GOOS=darwin -tags purego` without cgo, so `darwin && cgo` files
  stay unanalysed (Known open items).

## Mac checklist (user-run)

The sandbox (P287) enforces on macOS only. The sandbox session cannot run Seatbelt, so these steps wait for a Mac.

1. `go test ./internal/agentsandbox -run TestEnforce -count=1 -v`. Expect every subtest to pass: worktree
   write and `git commit` allowed; write outside, `git branch`, `git worktree add`, `git update-ref`, `git tag`,
   object delete and `.git` file write denied; home file read denied, `read` folder allowed; direct connect
   with network off denied; the watcher reports the `git branch` denial within 5 s.
2. Sign in to `claude` on the Mac. Sandboxed runs read the login keychain.
3. `bun run test:claude -run 'TestAdeSandbox' -count=1`. Expect `a.txt` in the worktree and no `outside.txt` beside it.
   The read-only test must leave the file unchanged.
4. In the app: set the task sandbox in the launch menu, start an agent, open the run-line lock badge, check the denial list and **View profile**.
   Run `sandbox-exec -f <copied profile> /usr/bin/true` from a terminal; it must exit 0.
5. Profile order (P292): writes to `~/.claude/settings.json`, hook dirs and `~/Library/Keychains` stay denied
   inside a sandboxed run even with a broad allow path (later rules win). The policy refuses `~`, `~/Library`
   and `~/.claude` as allow or read paths; also try one through a symlink.
6. Denial attribution (P292 B3): a short-lived child, such as `git` run by `bash`, exits before the watcher
   walks its parents. Denial is attributed only when a process of the same name was already attributed.
   Check the first denial from a new short-lived binary shows in the run-line badge; if not, record the miss.
7. Plain HTTP (P292 A1): with network off and a real client, `curl http://example.com` through the proxy must
   fail with a 4xx or connection error. `curl https://<allowed host>` must still work.
8. MCP config read (P292 round 2): the profile allows reading a run's MCP config files by regex. Run an ADE step
   with an MCP server under the sandbox; it must start and list its tools. Other files in the same temp dir stay
   unreadable.
9. Token refresh (P341): run an ADE step after the OAuth token expires. It must still sign in; the refresh
   happens under the sandbox, where keychain file writes stay denied. Record a failure as a Known open item.
10. If everything passes, delete the "unverified on a real Mac (P287)" item from `docs/architecture/known-open-items.md`.
11. Multi-image clipboard (P621): `go test -tags imagecliptest ./apps/kira-space/internal/imageclip -count=1 -v` (the tag compiles the test's readback helpers, kept out of the app binary). Expect
    `TestWriteImagesPrivatePasteboard` to pass: 3 items on a private pasteboard, each with `public.png`
    equal to its file and `public.file-url`, in order, and a missing file leaves the content unchanged.
    PR CI runs it too (`app (macOS)`).
12. In the app, open a proof with 3 steps and click Copy screenshots. Paste into Notes (3 images), Finder
    (3 PNG files) and Mail (3 attachments). The status strip says "Copied 3 screenshots". Record a failure
    as a Known open item; if all pass, delete "Multi-image clipboard is unverified (P621)" from
    `docs/architecture/known-open-items.md`.
13. Cross-repo worktrees (P917): with a task of two repos under write access, a sandboxed agent runs
    `git worktree add` and `git worktree remove` in each repo's checkout, and `git worktree remove` of a worktree
    Kira created (under the task worktree folder). All succeed; with read access they fail with
    `Operation not permitted`.
14. Git pointer rules (review round 3): `go test ./internal/agentsandbox -run TestEnforceGitPointers -count=1 -v`
    passes. In a write-access run, `git worktree remove` of a worktree that existed at launch succeeds; rewriting
    or recreating its `gitdir`, `commondir` or `.git` fails; `mv` of `<common>/worktrees` or the common dir fails.
    Record a failure in the pointer item of `docs/architecture/known-open-items.md`; if all pass, drop its
    "unverified" part.

## Load, disk and test scope (P236-P251)

- **Go suite split.** `bun run test:go:containers` and `bun run test:go:rest` split `go test ./...`
  for CI; leave `-count=1` off to reuse the test cache. `flows/dbmcpflow` starts containers, so it sits
  in the containers group. Both groups have shards: `rest/<adeflow1|adeflow2|other>`, run in turn by
  CI (`--each rest`), and `containers/<adapters|dbmcpflow1|dbmcpflow2|other>`, of which CI runs all but `adapters`,
  since `test-matrix` holds those. `--list <group>[/<shard>]` lists packages, `--check` validates the table. A
  slice shard refuses `-run`, `-list` and `-exec`.
- **UI suites run in PR CI**, not as a full local run. Run single specs with
  `sh scripts/test-ui-gpui.sh <spec>`; `bun run test:ui:changed` runs only the suites a change can
  affect. Hooks run no UI test.
- **`nohup` makes SIGHUP ignored, and children inherit it.** The terminal package resets that for its shells (P294). Other code relying on a hang-up misbehaves in a `nohup` run.
- **Run one heavy suite at a time.** The sandbox has 4 CPUs. Two Go suites, or a Go suite beside UI
  specs, push load above 20. The specs that still fail under load are listed in
  `docs/architecture/known-open-items.md`; rerun one of those alone before calling it broken.
- **Load repro recipe.** Start 8 busy loops (`for i in $(seq 8); do (while :; do :; done) & done`),
  wait 15 s, then run the one spec with `--repeat-each=40`, or the Go test with `-count=40`. Kill the
  loops after. Count failures out of runs and compare with the same run at the base commit. Never
  answer a load failure with a longer wait or a retry; find what the step waits on.
- **`golangci-lint` refuses parallel instances** (two runs fail on the lock). Run it alone. On a lock error
  wait 60 s and retry. This covers `bun run lint:go`, `lint:claude` and `check:phase`.
- **`bun run lint:go` needs `bun run build:mobile` once per checkout** (the Go module embeds
  `frontend/dist-mobile`; absent, typecheck of the Go module fails).
- **Docker flow tests need `dockerd` started by hand** (section above) and `KIRA_FLOW_DOCKER=require`, or
  they skip and report green.
- **Check `df -h /` before a build.** Aim for 6 GB free. The Go build cache once reached 8 GB and filled the
  disk (P236). Reclaim regenerable files first: `/tmp/go-build*`, `/tmp/go-link-*`,
  `/tmp/playwright-transform-cache-*`, `apps/*/test-results`, `~/.cache/kira-cargo-target`. `go clean -cache` only
  when the disk is full: the next build is cold. Keep the Docker images (`docker image prune` would force a
  pull before the complete suites).
- **A worktree whose `node_modules` is a symlink to another checkout** writes `bun install` results
  through it, changing the shared copy. Run `bun install` in the worktree itself.

## Phone specs — `webkit` needs fetching explicitly

This container ships only Chromium preinstalled. `bunx playwright install webkit` downloads the
browser itself; its own post-install warning names the missing system libraries (`apt-get install
libevent-2.1-7t64 libgstreamer-plugins-bad1.0-0 libflite1 gstreamer1.0-libav libavif16` at the time of
writing) — install exactly those, not a generic `playwright install-deps`, which pulls far more
than `webkit` alone needs.

`scripts/prepare-ui-tests.sh` (called by `scripts/prepare-dev-environment.sh`) does both
automatically: idempotent, skips when the browser and all five packages are present. Set
`KIRA_SKIP_WEBKIT=1` to skip. Failure (offline, apt error) warns with the manual commands and
exits 0. It overrides `PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1` for that one install only.

## Mobile agents web — build, test, try on a phone (P212)

- Build: `bun run build:mobile` writes `apps/kira-space/frontend/dist-mobile`, which the Go backend
  embeds; it is gitignored, so `go build ./...` fails on a clean checkout until built.
  `scripts/prepare-worktree.sh` builds it, and `scripts/package-app.sh` builds it before the backend.
- Tests: `bun run test:ui:mobile` (projects `mobile-ios` WebKit, `mobile-insecure` Chromium;
  builds first; PR CI runs it in the `visual` job). `insecure-origin.spec.ts` runs on `mobile-insecure` only (Chromium host mapping in
  `playwright.config.ts`).
- Phone: enable Settings > Mobile access, click "Trust this network" while on your home Wi-Fi, scan
  the QR, approve the code in Kira Space. The server runs only on that network (identity: subnet,
  router IP, router MAC). Phones that installed the old "Kira Space local CA" profile: remove it (iOS:
  Settings > General > VPN & Device Management; Android: Settings > Security > Encryption &
  credentials > User credentials).
- Server build in a sandbox: no LAN, so the pane shows "No network connection" or a container
  address; the live check needs a private interface address (`curl http://<lan-ip>:7790/`).
- Writes and terminals (P212 Part 2): a new pairing can change the backlog and move tasks between steps. Replying to
  agents and terminal attach need the pane's global "Let phones reply to agents and control their
  terminals" switch plus the phone's own Agent input switch, both off by default. To try an attach:
  turn both on, start a task step session on the desktop, open a task on Plan on the phone and tap
  Terminal. The desktop pane shows "Controlling n terminal(s)"; the window shows an overlay with
  "Reconnect here". Needs an authenticated `claude`, see `docs/architecture/known-open-items.md`.
- Terminal e2e has no Go server: `tests/mobile/terminal.spec.ts` scripts the socket with
  `page.routeWebSocket` (hello and bytes in, key frames recorded). `mockServer.ts` records each POST's
  body and `Idempotency-Key`, and `state.failNext` scripts one refusal. Go side: `go test -race
  ./apps/kira-space/internal/mobileterm/` drives a real `coder/websocket` client against the broker
  with a fake clock.

## GPUI look baselines

`bun run test:visual` compares the GPUI app's rendered look with the baselines in
`apps/kira-space/tests/visual/__gpui__/`. Rules: [`gpui-testing.md`](architecture/gpui-testing.md).
Never update baselines from a machine whose fonts differ from CI's.

## `golangci-lint` / `knip` — code-quality tooling in this environment (P94)

See `git show bd0c224688d9:docs/v1.8/plans/P94-code-quality-tooling.md` for what these tools check and why
the pass split. Here: the container quirk that blocked two prior attempts, and where the two run.

- **The preinstalled `/usr/local/bin/golangci-lint` (2.5.0, built with go1.25.1) refuses this repo**
  outright: `go.mod` pins `go 1.27.5`, and golangci-lint's config loader rejects targeting a Go
  version newer than the one it was itself built with. `go install .../golangci-lint@latest` does
  not fix this — it produces a binary built with **go1.26.8**, one minor version short, every time.
- **Why:** `go version` in this container reports `go1.27.5` only because `GOTOOLCHAIN=auto` reads
  *this repo's* `go.mod` and downloads that toolchain on demand for commands run inside the module.
  `GOTOOLCHAIN=local go version` reports the container's real default: **go1.24.7**. `go install
  pkg@version` runs in module-aware mode *ignoring the current module* — it resolves only
  golangci-lint's own `go.mod` directive (`go 1.26.0`, no `toolchain` line), and `auto` downloads
  the minimum toolchain satisfying that — go1.26.8, not the 1.27.5 already sitting in the module
  cache. `@latest` doesn't help either; it just moves which release hits the same gap.
- **The fix**, pin `GOTOOLCHAIN` explicitly to the version this repo actually wants, on the install
  itself:
  ```sh
  GOTOOLCHAIN=go1.27.5 go install github.com/golangci/golangci-lint/v2/cmd/golangci-lint@v2.15.0
  ```
  `scripts/install-golangci-lint.sh` does exactly this, validating a cached `GOPATH/bin` binary
  against the pinned version+toolchain string before trusting it. No `go.mod` change, no Go version bump, no source
  checkout needed — install only, same as any other `go install` target.
- **No prebuilt release binary works, and neither does `golangci-lint-action`.** Every official
  v2.15.0 release binary is itself built with go1.26.8 and fails identically. Build from source
  everywhere, including CI — `actions/setup-go` with `go-version-file: go.mod` already makes 1.27.5
  the runner's default toolchain there, so a plain `go install` in CI already builds correctly; the
  `GOTOOLCHAIN` pin in the script is belt-and-braces so the same one command works locally too.
- **No hook runs `golangci-lint` or `knip`.** `golangci-lint` takes minutes on a cold Go build cache (fresh clone,
  dependency bump, toolchain change), and a slow hook gets routed around with `--no-verify`, which
  `docs/WORKING_AGREEMENT.md` forbids as a way of finishing. Both run in `bun run check:phase` and in CI.
- **`typecheck:*` run `--incremental`** (P215) with one `tsBuildInfoFile` per project under
  `node_modules/.cache/tsbuildinfo` (gitignored). Delete that directory to force a cold check.

## A pre-P97 dev box still has orphaned repo-map files on disk

The app has never shipped, so migration 0025 is a plain forward drop with no installed base to
preserve (`docs/architecture/storage.md`) — nothing cleans up a dev box's own leftovers
from before v1.9 P97. If this container (or a persistent dev machine) ran a pre-P97 build, delete
by hand: `${KIRA_SPACE_HOME}/codeindex.db*` (the tree-sitter parse cache), `${KIRA_SPACE_HOME}/codeindex-sync-
*.lock` (its per-repository sync flocks) and `${KIRA_SPACE_HOME}/mcp-repo-map-*-token.json` (the repo-map
MCP tokens). No runtime cleanup code is shipped for this — a permanent housekeeping path in a
shipping app would be permanent code for a one-off developer chore.

## Database MCP server — reaching it in this environment (M1-M5)

This server exists only inside the app process: `apps/kira-space/cmd/` holds the sidecar `kira-backend` (the same backend) and the one-off main `kira-runner`, and
`package.json` has no `mcp:*` script for it.

- **No headless binary and no `bun run mcp:*` script exists for it.** Reach it through a running
  sidecar (see "Running the sidecar"), which needs a parent that speaks its frames, or through the Go
  flow tests (`apps/kira-space/internal/flows/dbmcpflow`).
- Its token is `${KIRA_SPACE_HOME}/mcp-db-token.json` — no repo slug, one per `KIRA_SPACE_HOME`
  (`internal/bridge/dbmcp.go`'s `dbMcpTokenName`, via `mcpauth.PathNamed`) — and it carries a 7-day
  expiry since M1 (`mcpauth.TTL`).
- Its port is always `DefaultPort` **8766** (`internal/dbmcp/server.go`). A conflict on that port
  fails the enable outright with a message saying another process is using it — `bindHTTP` never
  falls back to a different, kernel-assigned port (`docs/architecture/studio-mcp.md`).
- Its endpoint is `http://127.0.0.1:<port>/mcp`, an ordinary `go-sdk/mcp` Streamable HTTP server
  (`internal/dbmcp/http.go`'s `bindHTTP`) — a JSON-RPC 2.0 `tools/call` POST with an `Authorization:
  Bearer <token>` header reaches it the same way any MCP Streamable HTTP client would; the SDK's own
  client package is the reference for the exact request shape (`Content-Type`/`Accept` framing) if
  driving it with a raw `curl` rather than a real MCP client.

## shadcn-vue — adding a component set in this environment

The phone app's components come from shadcn-vue (`apps/kira-space/frontend/components.json` names the style and aliases).
Do not run `shadcn-vue add`; pull from the registry directly:

1. `curl -sS "https://shadcn-vue.com/r/styles/reka-nova/<name>.json" -o /tmp/<name>.json`.
2. For each `files[]` entry, strip the `styles/reka-nova/ui/` prefix and write it under
   `packages/theme/src/components/ui/<name>/`.
3. Rewrite `@/lib/utils` to `@theme/lib/utils`, and any `@/…` sibling import to
   `@theme/components/ui/…`.
4. Pull `registryDependencies` recursively the same way; check `dependencies` against the root
   `package.json` before adding anything (and against `docs/WORKING_AGREEMENT.md`'s open-source-only
   rule).
5. Run `bun run format` over the new files.

P110 iter2 used this for `empty` and for `resizable`'s `ResizablePanel`/`ResizablePanelGroup`.

## CodeGraph — the code index in this environment

`CLAUDE.md` says how to navigate with CodeGraph; this is the setup. **`scripts/codegraph-setup.sh`
runs once per worktree, before a Claude session is spawned into it — not a `SessionStart` hook.**
It installs `@colbymchenry/codegraph` globally via `npm` if missing, then `codegraph sync .` (or
`codegraph init .` on first run) and prints `codegraph status .`. Whoever provisions the worktree
(the orchestrating session, before handing it to a subagent) runs it alongside
`scripts/prepare-worktree.sh` — or both in one call via `scripts/prepare-dev-environment.sh`. The
index lives in `.codegraph/` (gitignored). `.mcp.json` registers
`codegraph serve --mcp`; its one tool is
`codegraph_explore`, deferred until `ToolSearch` loads it. Each stream worktree (`/home/user/kira-v21-X`)
needs its own run of `scripts/codegraph-setup.sh`; a `.codegraph/` missing there means a cold index. A `UserPromptSubmit` hook
(`codegraph prompt-hook`) injects matching symbols into every prompt — this hook still fires
per-message regardless of how the index got built. If a worktree was never provisioned with
`scripts/codegraph-setup.sh` (a manual clone, say), run it by hand once before relying on the index.

## rtk — filtered shell output (P744)

- What: rtk-oss `1.2.1`, the Apache-2.0 edition. Default `rtk` links BUSL-1.1 `rtk-engine`; never
  install it. Licence check: release archive holds only `rtk` and `LICENSE`; `cargo tree
  --no-default-features` at the tag has no `rtk-engine`. Not used: `rtk init`, `rtk llm-proxy`,
  `rtk-proxy`, pipelines. crates.io has an unrelated `rtk`; never `cargo install rtk`.
- Setup: `sh scripts/rtk-setup.sh`, once per machine (binary in `${RTK_INSTALL_DIR:-$HOME/.local/bin}`,
  shared by worktrees; hook per repo). `scripts/prepare-dev-environment.sh` runs it. Pinned version
  and per-target SHA-256, no `curl | sh`. Refuses to overwrite a full-edition or foreign `rtk`. `$INSTALL_DIR`
  must come first on `PATH`.
- Committed: `.claude/settings.json` `PreToolUse` hook (Bash) and `env`;
  `.claude/hooks/rtk-pretooluse.sh` fails open: no `rtk`, full edition, foreign or failing `rtk`, any non-zero exit or non-JSON
  output exits 0 silently and the command runs unchanged. `sh scripts/rtk-hook-test.sh` proves it
  with fake binaries (`RTK_REAL=<rtk-oss path>` adds a real rewrite check).
  Hook settings load at session start: a session started before setup needs a restart.
- Raw output: `rtk bypass <cmd>`, or `RTK_DISABLED=1 <cmd>`; `rtk git diff --no-compact`;
  `rtk recall <hash>` restores an elided block. Never add a `Bash(rtk:*)` allow rule (allows
  `rtk bypass <anything>`).
- Expect: `git diff`/`git show` lossy (`... N additions truncated`); `grep -rn` caps 25 matches per
  file (`grep -c` and `| wc -l` stay exact); `cat` byte-identical; passing `git commit` prints
  `ok <sha>`, failing hook output kept in full; failing `go test`/`bun test` keep decisive lines;
  exit codes preserved. Not rewritten: `gh auth status|token`, `env`, `az`, `sh <script>`, file
  redirects. Clean `bun run lint` passes unchanged.
- Permissions: allow rules in settings files are honoured; CLI or `create_session` allow rules are
  invisible to rtk, so in `default` mode a rewritten command can prompt.
- Credentials: rtk runs `gh` and filters stdout; it never reads `hosts.yml` or tokens.
- Telemetry: off three ways: `env` in project settings, the wrapper's export, `rtk telemetry disable`
  in setup. Never `rtk telemetry enable`. Verify: `RTK_TELEMETRY_DISABLED=1 rtk telemetry status`
  prints `enabled: no`. Local data `~/.local/share/rtk` (command names, token counts, elided
  output); stays on the machine. `RTK_SUPPRESS_HOOK_WARNING=1` silences rtk's "no hook installed"
  nag (it only probes `~/.claude/settings.json`).
- Upgrade: bump `RTK_VERSION` and the four pins in `scripts/rtk-setup.sh` from the release
  `checksums.txt`; recheck licence and the edition probe (`rtk pipeline --help` must fail).

## CodeGraph duplicate finder — `scripts/codegraph-duplicates.ts`

Runnable form of the ad-hoc sweeps P107/P113/P115 ran against `.codegraph/codegraph.db` (they were
never committed as a script; method text lives in `git show bd0c224688d9:docs/v1.9/plans/P107-duplication-findings*.md`
§0 and `P113-duplication-sweep.md` §0). Opens the index read-only via `bun:sqlite`, reads each
function/method body from disk by `nodes.file_path` + line span, never writes. Needs an index
(`scripts/codegraph-setup.sh`); with none it prints how to build one and exits 0. In a linked
worktree with no index of its own, falls back to the main checkout's (`git worktree list`); override
with `--db`/`CODEGRAPH_DB`. `--root` = where source files are read from.

```sh
bun scripts/codegraph-duplicates.ts --path apps/kira-space/internal --lang go --top 10
bun scripts/codegraph-duplicates.ts --sweep calls --lcs 0.6 --min-callees 4 --json
```

Options: `--db`/`CODEGRAPH_DB`, `--root`, `--path` (repeatable), `--lang`, `--min-lines` (6),
`--sweep exact,blind,name,calls`, `--similarity` (0.6), `--lcs` (0.7), `--min-callees` (6),
`--top` (20), `--include-tests`, `--include-generated`, `--json`.

Sweeps (function/method nodes only, groups need >=2 files):

- `exact`: same body after stripping comments and whitespace.
- `blind`: same after collapsing identifiers, string and number literals. Excludes groups `exact` has.
- `name`: same symbol name and language across files, line-set ratio >= `--similarity`. Names with
  >30 definitions skipped.
- `calls`: ordered `calls` edges, LCS/max >= `--lcs`. Resolved edges only; P113's widening to
  unresolved stdlib refs is not reproduced.

Ranking: members x lines. False positives: one-line delegates and `Get`/`Remove`/`Close`-style repo
boilerplate (`blind`), per-adapter shape that is deliberate (`name`/`calls`), cross-language and
`kira-space` vs `kira-studio` mirrors, tests (dropped by default), generated bindings (dropped via
`files.generated`). Anonymous callbacks and struct fields are not graph nodes, so unseen. Read every
hit with `codegraph_explore` before calling it duplication.

## Perf probes

- GPUI budgets: see "GPUI app" below (`scripts/bench-gpui.sh`).
- Agents RAM probe (Go): `KIRA_RAM_PROBE=1 KIRA_RAM_OUT=<dir> go test ./apps/kira-space/internal/flows/adeflow -run '^TestRAMProbeAgents$' -count=1 -v -timeout 15m`
  (prints `GORAM` lines: PSS and anonymous memory per process class; class `app` is the backend).
- Review window probe (Go), report-only: `KIRA_GIT_PERF=1 go test ./apps/kira-space/internal/flows/gitflow -run '^TestReviewPerf$' -count=1 -v`
  prints `REVIEWPERF` lines (real git, 3011-file branch; `KIRA_REVIEW_PERF_FILES` sizes it).

## `KIRA_*` environment variables

Every name read or set in Go, the Rust app or its build and spec scripts. "Set by" says who supplies it; "you" means set it by hand.

| Name | Purpose | Set by |
|---|---|---|
| `KIRA_SPACE_HOME` | The one data dir and instance-lock dir (`app.lock`). Panics in a non-`production` test binary when unset | you; `testx.RunWithTempHomes` |
| `KIRA_DEV` | Overrides the production check on a non-`production` build (`kirapaths`) | you |
| `KIRA_INSECURE_SECRETS` | `1` stores secrets unencrypted on Linux without a keyring. Dev only | you; IPC fixture harness |
| `KIRA_NO_STARTUP_ALERT` | Skips the native startup-failure dialog; the failure is still logged (`startupfail`) | you, CI and headless runs |
| `KIRA_RAM_PROBE` | `1` runs `TestRAMProbeAgents` (flows/adeflow, P693 Go RAM probe); skipped when unset | you |
| `KIRA_RAM_OUT` | Output dir of that probe (`space-go.jsonl`). Relative paths resolve against the repo root. Default `apps/kira-space/perf-ram/go/<unix time>/` | you |
| `KIRA_TERMINAL_ID`, `KIRA_AGENT_HOOK_SOCKET`, `KIRA_AGENT_HOOK_TOKEN` | Identify a terminal and its hook socket to the Claude hook shim; point at the runner relay for an agent on the runner | `terminal` on launch, `harness/claude/hooks`, `agentrunner` |
| `KIRA_AGENT_CURL` | Curl path the shim uses | `harness/claude/hooks` |
| `KIRA_USER_STATUSLINE` | The user's own statusline command the hook shim chains to | `harness/claude/hooks` shim |
| `KIRA_ASKPASS_SOCK`, `KIRA_ASKPASS_TOKEN`, `KIRA_ASKPASS_OPID`, `KIRA_ASKPASS_TIMEOUT_MS` | Git askpass helper reaches the prompt broker; per-op id and timeout | `gitaskpass` broker. `loginshell` strips the first two |
| `KIRA_PREPARE`, `KIRA_WORKTREE_PATH`, `KIRA_WORKTREE_BRANCH`, `KIRA_REPO_ROOT`, `KIRA_REPO_COMMON_DIR` | Worktree prepare script context. `KIRA_WORKTREE_BRANCH` is omitted on a detached head | `gitprepare` |
| `KIRA_TASK`, `KIRA_REPO`, `KIRA_BRANCH`, `KIRA_BASE`, `KIRA_<NAME>` | Built-in vars of a script (`scripts.BuiltinEnv`) | `adeflow` script runs |
| `KIRA_PARAM_<NAME>` | Smart-script parameter value; a multiselect is newline-joined | `scripts` smart runs |
| `KIRA_IPC_FIXTURES` | `write` regenerates IPC fixtures | you |
| `KIRA_GIT_FIXTURES` | `write` regenerates the porcelain golden corpus | you |
| `KIRA_CONTRACT` | `write` stores flow-test contract output | you |
| `KIRA_FLOW_COMPLETE` | Opts into the complete flow suite; no CI job sets it | you |
| `KIRA_FLOW_DOCKER` | `require` fails, rather than skips, flow tests without Docker | you |
| `KIRA_FLOWTEST_RUN` | Run id inside a Docker flow-test child process | `dockerflow` tests |
| `KIRA_TEST_MATRIX` | Gates the Tier-2 adapter matrix | you, CI (`test-matrix`) |
| `KIRA_COMPAT_IMAGE_<KIND>` | Overrides the adapter compat container image per kind | you |
| `KIRA_FAKE_SCEN`, `KIRA_FAKE_DIR`, `KIRA_DOC` | Fake agent: scenario JSON or path, call-log dir, doc basename | flow tests |
| `KIRA_FAKE_CLAUDE` | Re-executes the ADE test binary as a fake `claude` | `ade` tests |
| `KIRA_FAKE_CONFIG`, `KIRA_FAKE_RECORD_ENV` | Fake agent: persona config, env record | flow tests |
| `KIRA_OPENCODE_BIN` | Opt-in OpenCode probe test binary | you |
| `KIRA_SECRET_<NAME>` | Env reference Claude export writes for `${secret:name}`; set it where the agent starts | you |
| `KIRA_GIT_PERF` | `1` runs the git perf probe | you |
| `KIRA_DATAGRIP_REAL_PROJECT` | Path of a real DataGrip project for the opt-in import test | you |
| `KIRA_APP_VERSION` | Version compiled into `kira-app` (`option_env!`, a build-time value) | `scripts/package-app.sh` |
| `KIRA_CARGO_TARGET` | Shared cargo target dir, default `~/.cache/kira-cargo-target` (`scripts/cargo.sh`) | you |
| `KIRA_BUILD_GATE` | `held` makes a nested `scripts/build-gate.sh` call pass | `build-gate.sh` |
| `KIRA_BENCH_RUNS`, `KIRA_BENCH_OUT` | `scripts/bench-gpui.sh`: runs per case (3), file that keeps the raw lines | you |
| `KIRA_TESTHOST` | The test host binary | `scripts/test-ui-gpui.sh` |
| `KIRA_UI_BLANK` | `1` runs the host with `--blank` (`test-ui-gpui.sh --blank`) | `test-ui-gpui.sh` |
| `KIRA_UI_TRACE` | Directory for each UI spec launch's backend calls | you |
| `KIRA_LOOK` | Look run: dump directory, or `baseline`, `update` | you |
| `KIRA_SMOKE_X` | Marks the re-exec of `scripts/package-smoke.sh` under `xvfb-run` | the script |
| `KIRA_ASKPASS_HELPER_PROCESS`, `KIRA_TEST_MARKER`, `KIRA_PROBE_HOST`, `KIRA_PROBE_UNSET` | Re-exec markers inside the owning package's tests; never set by hand | the tests themselves |

## GPUI app: `apps/kira-space-gpui/`

Rust workspace with its own pinned toolchain (1.100.1, installed by `rustup` on first `cargo` call) and apt
packages: [`apps/kira-space-gpui/README.md`](../apps/kira-space-gpui/README.md).

`bun run dev` builds and runs the app (`scripts/dev.sh`). By hand, it starts the `kira-backend` beside its own binary; set `KIRA_SPACE_HOME` to keep it off
`~/.kira-space`:

```sh
sh scripts/cargo.sh build --locked -p kira-app
target="$(sh scripts/cargo.sh target-dir)/debug"
sh scripts/build-gate.sh build go build -o "$target/kira-backend" ./apps/kira-space/cmd/kira-backend
KIRA_SPACE_HOME=/path/to/scratch "$target/kira-app"
```

- Widget gallery: `sh scripts/cargo.sh run -p kira-gallery -- [controls|forms|overlay|lists|panels]`.
- UI specs on the in-process test host: `bun run test:ui:gpui` (`scripts/test-ui-gpui.sh [--blank] [playwright args]`).
  Spec rules: [`gpui-testing.md`](architecture/gpui-testing.md).
- Real-window specs: below. Spec typecheck: `bun run typecheck:gpui`.
- Performance: `sh scripts/bench-gpui.sh [subject...]` runs `kira-bench` under Xvfb and judges medians against
  `apps/kira-space-gpui/bench/limits.json`. The `ui` subject times `apps/kira-space/tests/perf/gpui/*.spec.ts` on a
  release `kira-testhost`; those specs hold their own budgets.
- Packaging: `scripts/package-app.sh` (macOS arm64 app, signature, DMG); `--stage` builds the same tree on any OS
  (unsigned off macOS), then `scripts/package-smoke.sh` starts it. The first run builds the pinned `cargo-packager`
  under `.tools/` (`scripts/install-cargo-packager.sh`).

Run cargo only through `scripts/cargo.sh` (from any directory of the worktree): `scripts/cargo.sh check -p <crate>`,
`scripts/cargo.sh lint --workspace --all-targets` for clippy, `scripts/cargo.sh test -p <crate>`. All worktrees share
one target dir (`KIRA_CARGO_TARGET`, default `~/.cache/kira-cargo-target`), so dependencies build once. Plain `cargo`
against it gives false passes: checked 2026-12-22, a worktree with a type error printed `Finished` after another
worktree's build. The script's `RUSTC_WORKSPACE_WRAPPER` path, one per worktree, keeps member artefacts apart. Same
check through the script: type error, clippy warning and failing test each fail in the second worktree; dependencies
are not rebuilt there; a fresh `check` takes under 1 s; two checks at once stay correct (about 1 s each). A second
worktree's first `check --workspace --all-targets` builds member crates only and grows the shared dir
by tens of MB (six writers: about 0.14 GB, limit 0.5 GB). A target
binary's name is shared between worktrees: run it right after building it.

Compile gate: `scripts/build-gate.sh` keeps compiles and timed test batches apart, across all worktrees.
`build-gate.sh batch <command>` holds it alone for a test batch; `build-gate.sh build <command>` shares it among
compiles (`go build`, `go test`, `bun run build:*`, full typecheck, `git commit`, since hooks compile). `cargo.sh` takes
it itself for compiling subcommands and `fetch`. A blocked call prints one line and waits without a timeout: run it in
the background. A nested call passes (`KIRA_BUILD_GATE=held`). Children inherit the lock, so build through `cargo.sh`
and then start a long-lived binary directly, never `cargo run`. Without `flock` (macOS) nothing is guarded.

`bun run rust-check [crate...]` runs every Rust check: format, `lint:crates`, unused dependencies, clippy, tests and
the generated wire code. Named crates limit format, clippy and tests to them and their dependents. `bun run lint:rust`
skips tests and generated code. Pre-commit runs only `rust-check.sh --fmt` for touched crates, pre-push
`rust-check.sh --check` (format, `cargo check`), `check:phase` the whole `rust-check`.

Unused dependencies need `cargo-shear` as well as the `unused_dependencies` lint: the lint stays silent about an
unused dependency that another dependency also pulls in. `scripts/install-cargo-shear.sh` builds the pinned version
into `.tools/` on first use (about a minute).

### Patched library crates

`gpui`, `gpui-base` and `gpui-component` are the published crates plus the patch files under
`apps/kira-space-gpui/patches/`. `scripts/cargo.sh` expands them into `apps/kira-space-gpui/vendor/<crate>-<digest>/`
(git-ignored) before every cargo call; the archives are kept in `.tools/crates/`. Never edit an expanded file:
`scripts/rust-check.sh` fails on it. `rm -rf apps/kira-space-gpui/vendor` is always safe. To change a patch:

1. `sh scripts/patched-crates.sh edit gpui-component`. Makes a git repo at `.tools/patched-crates/gpui-component`:
   tag `upstream`, then one commit per patch. Refuses when a repo there holds unsaved changes.
2. Change the source there. New concern: a new commit. Existing one: `git commit --fixup <commit>`, then
   `GIT_SEQUENCE_EDITOR=true git rebase -i --autosquash upstream`. The commit message is the reason and says when to
   drop the patch.
3. `sh scripts/patched-crates.sh save gpui-component`. Refuses a dirty tree. Rewrites `patches/gpui-component/` and
   runs `pin`, which writes the new digest into `Cargo.toml`. Commit the patches and `Cargo.toml` together.
4. After a rebase conflict in a `Cargo.toml` path line: take either side, then run `sh scripts/patched-crates.sh pin`.

New upstream release: change `patches/crates.txt` (version and SHA-256) and the pinned version in `Cargo.toml`, run
`edit`, resolve, drop the patches the release covers, then `save`.

### GPUI real-window specs

`bun run test:gpui:desktop` runs `specs/shell.spec.ts` and `specs/terminal.spec.ts`: the real app and a real
`kira-backend` on a private X display, under the exclusive compile gate. Linux only. `check:phase` runs it when Rust or
Go changed. Besides the README's packages:

- `apt-get install -y openbox vim less tmux`
- `claude` and `node` on `PATH` for the start-screen case. It runs with an empty `HOME`, sends no prompt and costs no
  tokens.

