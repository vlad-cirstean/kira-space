# Packaging: local build and verification

See the [README](../README.md) for what the app is and how to run it.

Kira Space ships as an unsigned (ad-hoc), local, arm64-only macOS build. One app, one bundle, one DMG (P537).

The bundle is the GPUI app: the `kira-app` shell, the `kira-backend` Go sidecar and three runners (P967).
`scripts/package-app.sh` builds the binaries and stages them; [`cargo-packager`](https://github.com/crabnebula-dev/cargo-packager)
(Apache-2.0 OR MIT, pinned 0.11.8, build tool only) assembles the `.app`, signs it ad hoc and writes the DMG.
Its config is `apps/kira-space/build/Packager.toml`. Checks: `scripts/verify-packaging.sh`.

The Wails app and its Task pipeline (`apps/kira-space/Taskfile.yml`, `build/darwin/Taskfile.yml`) stay in the tree
until P968; `bun run dev` still uses them. Nothing ships from them: `wails3 task darwin:package:dmg` run by hand
still builds the old app.

## 1. Building locally

Requires macOS 26 on arm64, Bun, Go (`go.mod`), Rust via `rustup` (the toolchain is pinned in
`apps/kira-space-gpui/rust-toolchain.toml`), Xcode 26 (`actool`) and the Metal compiler
(`xcodebuild -downloadComponent MetalToolchain`).

```sh
bun run package          # prepackage runs scripts/setup.sh, then scripts/package-app.sh
```

The first run builds the pinned `cargo-packager` under `.tools/` (`scripts/install-cargo-packager.sh`).

Steps of `scripts/package-app.sh`:

1. Read `info.version` from `build/config.yml`.
2. `bun run build:mobile` (the backend embeds the phone app).
3. Release build of `kira-app`; `go build` of `kira-backend` and the three runners.
4. `actool` compiles `build/appicon-xmas.icon` to `Assets.car`.
5. Stage binaries, runners, icons, `Assets.car`, the version-stamped `Info.plist`, `entitlements.plist` and
   `Packager.toml` (plus a `version` line) in a temporary input directory.
6. `cargo-packager --formats app,dmg`, then `codesign --verify --deep --strict`.
7. Move the results into `apps/kira-space/bin`. A failed run leaves the previous bundle.

Artifacts:

- `apps/kira-space/bin/Kira Space.dmg`: the shipped artifact, the app and an `/Applications` shortcut, ad-hoc
  signed. `cargo-packager` names it `Kira Space_<version>_aarch64.dmg`; the script renames it.
- `apps/kira-space/bin/Kira Space.app`: the bundle the image holds.

**Bundle layout:**

```
Kira Space.app/Contents/
  Info.plist                     build/darwin/Info.plist, version stamped, merged over cargo-packager's keys
  MacOS/Kira Space               kira-app; the name must equal CFBundleExecutable
  MacOS/kira-backend             Go sidecar
  Resources/icons.icns           fallback icon
  Resources/Assets.car           compiled icon (§6)
  Resources/runner/<os>-<arch>/kira-runner   darwin-arm64, linux-amd64, linux-arm64
```

`scripts/package-app.sh --stage` builds the same tree from host binaries on any OS into `bin/stage`, without
`Assets.car` or a DMG, unsigned off macOS. `scripts/package-smoke.sh` starts it on Linux.

## 2. Config summary

**`apps/kira-space/build/Packager.toml`**: product name, identifier, the two binaries, icon, resources, our plist
(`info-plist-path`), ad-hoc `signing-identity = "-"` and the entitlements file.

**Signing.** `cargo-packager` signs every Mach-O inside out, then the app, then the DMG. It always adds the hardened
runtime to binaries, ad hoc included, and has no switch. `build/darwin/entitlements.plist` grants
`com.apple.security.cs.allow-unsigned-executable-memory`: without it `wazero` (the SQL parser in `kira-backend`) falls
back to its interpreter. Every signed file gets the same entitlements. The signing identifier of `kira-backend` is its
file name.

**DMG.** `cargo-packager`'s default layout (no background, 128 px icons, the `create-dmg` script it downloads from
GitHub at a pinned commit). With `CI=true` it skips the Finder layout step, so an image built in CI has no window
layout. A local build scripts Finder, and macOS may ask for Automation permission.

**`apps/kira-space/build/darwin/Info.plist`**: `CFBundleName` and `CFBundleExecutable` `Kira Space`,
`CFBundleIdentifier com.kirathecat.kira-space`, version keys `0.0.0` (stamped in the bundle's copy),
`CFBundleIconFile` `icons`, `CFBundleIconName` `appicon-xmas`, `LSMinimumSystemVersion` `26.0.0`, and the generated
document-type block (rerun `go run ./apps/kira-space/tools/gendoctypes` after changing types). `cargo-packager` adds
`CFBundleDevelopmentRegion`, `CFBundleDisplayName`, `CFBundleInfoDictionaryVersion`, `CSResourcesFileMapped` and
`LSRequiresCarbon`.

The minimum macOS is 26.0 on purpose (`LSMinimumSystemVersion`, `install.sh` preflight, README and site copy; S14
guards the plists). The script sets `MACOSX_DEPLOYMENT_TARGET` and `-mmacosx-version-min` to 26.0.

### Where the version comes from

`build/config.yml`'s `info.version` is the single source. `scripts/package-app.sh` stamps it into `kira-app`
(`KIRA_APP_VERSION`), `kira-backend` (`internal/buildinfo.Version`), the runners and both plist version keys. A build
outside the script reports `0.0.0-dev`. The root `package.json`'s `version` is not it.

**Keychain consequence of ad-hoc signing.** Credentials are encrypted under an AES-256-GCM key held in
a macOS Keychain generic-password item (`internal/secrets/keyring_darwin.go`, service
"Kira Space Secrets"). Keychain ACLs are keyed to a stable code-signing identity, which is
exactly what ad-hoc signing defers, so the first launch after installing a new build may show one
"Kira Space wants to use your confidential information stored in…" prompt; **Always Allow** answers it
permanently for that build. Expected, and the honest cost of deferring signing — not worth working
around with a bundled private key.

**Whether ad-hoc signing affects `LAContext.evaluatePolicy` too is an open question (P14 F7 item
1), not yet answered.** The credential-reveal confirmation gate (`internal/localauth`) calls
`LAContext.evaluatePolicy(.deviceOwnerAuthentication)` to confirm the device owner before
decrypting a saved password for display; whether an ad-hoc-signed bundle is allowed to present that
prompt at all has not been confirmed on real hardware. If it turns out not to be, the app is still
correct — it falls back to the existing in-app confirmation dialog (`confirmDialog()`) exactly as
it does on Linux — but "macOS Touch ID confirmation" would then be a Developer-ID-signing-only
capability until this app is properly signed. §6.3 of
`docs/HISTORY.md (v1.1 P14)` is where the answer, once observed on a
real Mac, gets recorded.

## 3. Verified off macOS

On Linux, `package-app.sh --stage` runs the same `cargo-packager` config and yields the layout in §1,
`package-smoke.sh` starts it, and `verify-packaging.sh` checks it. Code signatures, `actool`, the DMG, Gatekeeper
and the app on macOS need a Mac: the `app (macOS)` PR job covers build, signature and `verify:packaging`, §4 the rest.

## 4. Human checklist (run on macOS 26+ arm64)

Every item is a pass/fail a human should record here after running it for real. Since P295 these run after the release is published (§7), against its published assets, not before it. Items 1–3, 10 and 11
are also checked automatically on macOS by `release.yml`'s own "Assert packaged bundle and disk
image" step (§7) — but this list is
only updated from an *observed* run, never from expectation. The items marked **pass (P10)** were
observed on macOS 26.5.2 arm64 while wiring up the DMG; everything still marked *not yet run* needs a
human to launch the packaged app and use it.

Items 1-3, 10 and 11 were observed on the Wails bundle and are not yet run on the GPUI one.

1. `bun run package` completes. — *not yet run* on the GPUI bundle
2. `codesign -dv --verbose=2 "apps/kira-space/bin/Kira Space.app"` reports `Signature=adhoc`. There is no
   nested vendored Node binary to check separately any more (P58f M10). — *not yet run* on the GPUI bundle
3. `bun run verify:packaging` passes against the real bundle — i.e. A1/A3/N2 actually execute
   instead of reporting "skipped". — *not yet run* on the GPUI bundle
4. Launching the app shows the workbench with the engine status dot green — "the engine" is this
   process itself now (P58f D11), so there is no vendored runtime for a missing-file check to name;
   a launch failure here is an ordinary Go panic/crash, not a missing-sidecar error. — *not yet run*
5. Gatekeeper: an unsigned, unnotarized build needs right-click → Open, or
   `xattr -dr com.apple.quarantine "/Applications/Kira Space.app"`. Expected, not a defect. —
   *not yet run*
6. `~/.kira-space/` is created with `kira.db`, `config/` and `logs/` on first launch — the real home, since
   `KIRA_SPACE_HOME` is unset in a packaged run. An older database fails with a clear alert instead of migrating (see `docs/architecture/storage.md`, one baseline per database). — *not yet run*
7. Create a connection, expand the tree, open a data tab, scroll, open the cell editor, quit cleanly.
   The View menu has no Reload / Toggle DevTools in a `-tags production` build. — *not yet run*
8. Kafka: connecting is **expected to succeed** in a packaged build — Kafka has been served
   in-process by the native Go adapter since P58e M9, and as of P58f M10 there is no Node engine
   left for a native-module `require()` to fail against even in principle. — *not yet run*
9. Cold start: launch 3 times, discard the first, take the median from the startup log line in
   `~/.kira-space/logs/`; record against the ≤ 1500 ms target. RSS cross-check: rebuild the
   5-connection/10-tab scenario by hand and sum the app's processes via `ps -o rss=`, against 350 MB —
   expect a materially better number than any pre-P58f measurement, since there is no second
   process's baseline RSS to add on top of the webview and shell any more. —
   *not yet run, see `docs/PERF.md` §3, whose recorded numbers still predate this bundle*
10. Record the `.app` on-disk size (`du -sh`, lever L-D, budget ≤ 300 MB) — expect a large drop from
    any pre-P58f measurement, now that the ~126 MB vendored `runtime/` tree is gone. — *not yet run* on the
    GPUI bundle (the Linux stage tree is near 290 MB, close to the budget)
11. The disk image mounts, holds `Kira Space.app` beside an `/Applications` symlink, carries the app icon as
    volume icon and reports `Signature=adhoc`; dragging the app onto Applications installs it. — *not yet run*
12. **Removed in P243 Part 2** — the extension install button and `.vsix` bundling no longer exist.

**P119's curl installer and in-app update, items 13-20 — none of these can run in this Linux
sandbox.** They need a published release with both DMGs, which only the first real run of the
patched `release.yml` produces; §11.3 in `docs/HISTORY.md (v1.9 P119)` has the
full step-by-step. All *not yet run*.

13. Fresh machine, no app installed: the Studio curl command installs and opens the app with **no**
    Gatekeeper prompt (`xattr -p com.apple.quarantine` on the installed `.app` reports no such
    attribute). Repeat for Space.
14. Running the same command again while the app is open fails with "Quit Kira Space first" —
    nothing changed, no disk image left mounted, no stale `/Applications/.studio-install.*`.
15. An older stamped build, launched, auto-opens the update dialog naming both versions; **Later**
    closes it without re-opening on the next launch for that same version; clicking the status-bar
    item reopens it on demand.
16. **Update** shows an installing state, quits the app once staged, reopens the new version within
    about a minute, and the About dialog and `install.log` both show the new version. Repeat for
    Space.
17. **Cancel** during install returns to idle with no leftover `kira-install` process, mount, or
    staging directory.
18. A failure after hand-off (bundle made immutable before the swap) relaunches the old version and
    shows an alert naming the install log.
19. Whether any macOS App Management privacy prompt appeared during the self-replace, in which
    mode, and what the user had to grant (§2.6's own open risk).
20. A dev build makes no request to `github.com` or `api.github.com` at all (no update item, no dialog) — checked
    with Little Snitch or `nettop` during a `bun run dev` session.

## 5. Off-macOS: what `verify:packaging` proves

`codesign`, `PlistBuddy`, `vtool` and `assetutil` do not exist off Darwin. With no bundle, `verify-packaging.sh`
skips the artefact checks and passes on the static ones; on a stage tree it checks contents, versions, build tags and
size. A green `verify:packaging` on Linux never proves a release bundle.

## 6. Known gaps

- **Ad-hoc signature only** (identity `-`). No Developer ID, no notarization: a disk image downloaded by a browser is
  Gatekeeper-blocked; `install.sh`'s own download is not. With a Developer ID, `cargo-packager` imports
  `APPLE_CERTIFICATE` and notarizes the `.app`; the DMG is signed, not notarized.
- **§4 is unrun on the GPUI bundle.**
- **`Assets.car` ships, compiled from a full-bleed `appicon-xmas.icon` (P349).** The SVG layer fills the whole 1024
  canvas with no rounded clip, because the system applies the squircle mask. The tracked `icons.icns` is the
  fallback icon. `verify-packaging.sh` checks the sources, and `Assets.car` and `CFBundleIconName` in the bundle.

## 7. CI, releases, install and update

**Status:** applied. `.github/workflows/` holds `pr.yml`, `pr-auto-merge.yml`, `release-on-merge.yml`,
`release.yml`, `release-retention.yml`, `cache-warm.yml` and `pages.yml`
(`db-compat.yml` and `test-matrix.yml` existed at one point but were folded into `release.yml`'s own
jobs, see `docs/architecture/testing.md`).

**`pr.yml`** (trigger: `pull_request` to `main` plus `workflow_dispatch`; no push, so `main` is reached
only through a PR). Only the five aggregates (`ui (Linux)`, `ui-gpui (Linux)`, `go (Linux)`, `test-matrix (Linux)`, `db-compat (Linux)`) and the `go-split` consumer `go-shard` `needs` anything; every other job starts at once:

| Job | Runner | What it does |
|---|---|---|
| `checks (macOS)` | `macos-26` (pinned, not `macos-latest`) | cgo-aware `go vet`/build (catches darwin build-tag breaks) and the darwin&&cgo-only test packages; `bun run verify:packaging` (S18 runs the source-only scan under macOS grep) |
| `checks (Linux)` | `ubuntu-latest` | lint and rule checks, typecheck, frontend builds, golangci-lint (root and nested modules), Go and TS dead code, cycles, duplication, licences, audits, `verify:packaging` and the bun unit tests |
| `ui (Linux, shard N/10)` | `ubuntu-latest` | Playwright `ui` project in 10 shards, fail-fast off |
| `ui (Linux)` | `ubuntu-24.04` | Aggregate: fails unless every shard passed. The required-check name for ui |
| `ui-extra (Linux)` | `ubuntu-latest` | ipc-frontend, ui-clipboard, ui-heap, the phone app (`mobile-ios`, `mobile-insecure`), the look compare's self-check, then ui-timing alone on an idle machine |
| `rust (Linux)` | `ubuntu-24.04` | `scripts/rust-check.sh`: format, crate rules, cargo-shear, clippy, tests and generated wire code of `apps/kira-space-gpui` |
| `ui-gpui (Linux, shard N/4)` | `ubuntu-24.04` | The UI specs on the GPUI test host, fail-fast off |
| `ui-gpui (Linux)` | `ubuntu-24.04` | Aggregate: fails unless every shard passed. The required-check name for ui-gpui |
| `gpui-window (Linux)` | `ubuntu-24.04` | The specs that need a real window, under Xvfb on lavapipe |
| `app (macOS)` | `macos-26` | The GPUI bundle and disk image (`scripts/package-app.sh`), `verify:packaging`, then clippy of the shipped crates, macOS-only code included |
| `app-stage (Linux)` | `ubuntu-24.04` | The staged bundle (`package-app.sh --stage`), started by `scripts/package-smoke.sh`, then `verify:packaging` |
| `visual (Linux)` | `ubuntu-latest` | Playwright `visual` project (webkit) |
| `site shots (Linux)` | `ubuntu-24.04` | `bun run screenshots`; a console error or fixture miss fails the PR |
| `go-split (Linux)` | `ubuntu-24.04` | Prints the `go-shard` matrix from `scripts/go-test-split.sh --matrix rest`, so the shard list lives only in the script |
| `go (Linux, <shard>)` | `ubuntu-24.04` | Go packages that start no container, in shards `adeflow1`, `adeflow2` (`flows/adeflow` split by test name, round robin) and `other` (everything else), 12 min, `go test -timeout 7m` |
| `go (Linux)` | `ubuntu-24.04` | Aggregate: fails unless `go-split` and every shard passed. The required-check name for go |
| `go-containers (Linux)` | `ubuntu-24.04` | Go packages that start Testcontainers (adapters, `ipcfixture`, `dockerflow`, `dbflow`, `dbmcpflow`), one job, 15 min, `go test -timeout 7m`. Restore-only per-bundle image caches (`tc-images-*`); a miss pulls only the missing kinds through the mirror. No bun, bindings or real frontend build |
| `test-matrix (Linux, <group>)` | `ubuntu-24.04` | Complete auth/config matrix (P25), one job per group (postgres, mysqlfamily, clickhouse, rest), 12 min. Restore-only per-group image cache keyed on the group's pinned image list; a miss pulls through `mirror.gcr.io` (P614) |
| `test-matrix (Linux)` | `ubuntu-24.04` | Aggregate: fails unless every group passed. The required-check name for the matrix |
| `db-compat (Linux, min\|max)` | `ubuntu-24.04` | Conformance against each kind's oldest or newest server (P16), 12 min, images pulled through the mirror (no cache: about 12 GB would pass the 10 GB repo cache limit) |
| `db-compat (Linux)` | `ubuntu-24.04` | Aggregate: fails unless min and max passed. The required-check name for db-compat |

The bundle assertion lives only in `release.yml`'s own "Assert packaged bundle and disk image" step.

**Chapter PR to release (P330).**

1. The close phase pushes `chapter/vX.Y.Z` and opens the PR to `main`.
2. `pr-auto-merge.yml` refuses a malformed head or an existing tag, then enables squash auto-merge.
3. `pr.yml` runs. Once the ruleset's required checks pass, GitHub merges. A failed check stays
   failed until a fix lands on the chapter branch (CLAUDE.md "PR CI"); nothing reruns it.
4. `release-on-merge.yml` tags the squash commit (`merge_commit_sha`) as `vX.Y.Z`, dispatches
   `pages.yml` and `cache-warm.yml` (once per merge, deduplicated by the warm run's title), and
   dispatches `release.yml -f tag=vX.Y.Z`. A merge made with `GITHUB_TOKEN` starts no workflow
   except `workflow_dispatch` and `repository_dispatch`. So it has four entry points into one
   idempotent script: `workflow_run` of `PR` (waits for the merge), `pull_request: closed` (a human
   merge), an hourly sweep (whatever both missed), and a manual dispatch.

**Main cache warming (P330).** `pr.yml` has no push trigger, and PR runs save caches into their own
`refs/pull/N/merge` scope, which no other PR or release restores. `cache-warm.yml` runs on `main`
after each merge and saves what `pr.yml` restores: Go modules, the four Go build kinds
(`macos`, `checks`, `go-rest`, `go-ct`), bun, the `wails3` CLI, bindings, tsbuildinfo, the
golangci-lint binary, both Playwright browser sets, the five Testcontainers image bundles
(`tc-images-<os>-<bundle>-<pins-hash>`, one tar of only the bundle's test images; the hash changes only when
an image pin changes) and the four per-group `test-matrix` image caches (`matrix-images-*`; each on a miss only).
It installs and compiles, no tests: `go test -run '^$' -exec true` builds test binaries and runs
nothing. Cost: about 30-55 runner-minutes in parallel per merge, free on a public repo. On a private
repo the macOS job bills at 10x, about 190 billed minutes in total.

**Cutting a release** (`release.yml`, on tags matching `v*.*.*` or dispatched with a `tag` input, P119 one tag for both apps, P295 direct publish):

1. `release-on-merge.yml` creates the tag. A manual `git tag vX.Y.Z <sha> && git push origin vX.Y.Z`
   still works and starts `release.yml` through its tag trigger. The `build` job writes the tag (minus its `v`) into both apps' `build/config.yml`
   `info.version` in its own checkout — no pre-tag version-bump commit is needed — and from there
   each reaches its own binary, About dialog and bundle `Info.plist` (see "Where the version comes
   from"); it asserts both writes landed before building.
2. `tag` resolves the tag to a commit and refuses a tag that already has a published release, and
   a non-prerelease tag whose commit is not on `main`; then `build (macOS)` starts at that commit. `build` restores the setup action's
   caches from `main` and saves none; `cache-warm.yml` is what fills `main`'s caches. It fetches the Metal compiler
   when Xcode lacks it, runs `bun run package` (90 minute limit), names the image
   `kira-space-macos-arm64.dmg`, runs `verify:packaging` and the
   bundle and disk image assert, hashes the image and uploads it as artifact `release-dmgs`.
   PR-only checks (lint, typecheck, the adapter matrix, db-compat) do not rerun here; `main` takes only
   PR merges, which the ruleset gates on PR CI, and `tag` refuses any other commit.
3. `publish` (ubuntu) runs only when `build` passed. It first refuses a tag that moved since
   `tag` resolved it, re-checks the artifact hashes, refuses
   a tag that already has a published release, creates a draft with the disk image, builds the
   release index from the releases listing (`go run ./scripts/releaseindex`, digests are GitHub's own;
   a line must equal the local size and sha256) and uploads it as `kira-space-releases.txt`
   (prereleases get none), verifies both assets (`state`, `size`, `sha256` digest), then publishes with one API call. A failed job leaves
   no release and no draft; a failure after the draft exists deletes it.
4. The release is public at once and `/releases/latest` serves it. The §4 real-hardware checks run
   after publish against the published assets. A failure found there means a fixed next patch tag
   (the updater offers only strictly newer versions); optionally delete the bad release so
   `/releases/latest` falls back to the previous one and the updater's step target falls back to
   the previous last patch. Installed copies are not downgraded. Never delete a kept
   release, or its assets, by hand: retention (below) keeps each minor's last release because the
   updater steps to it. `install-smoke` runs `install.sh` three times, no retry or delay: the latest-release path,
   `--tag=<tag>` over it, then (plain tag, patch not 0) a self-update from the lowest release of the tag's minor in the index,
   without `--tag`, which must stage `<tag>`. After each install it waits for `kira-backend` to run, stops the app and
   requires both processes gone. It then asserts no run logged `using the GitHub API`.
   Never re-dispatch `release.yml` for a tag retention deleted: `publish`
   refuses only a tag that has a published release, so it would republish an old version.

Recovery:

- Flaky job: "Re-run failed jobs".
- Tag moved after a failed run: start a new run (`gh workflow run release.yml -f tag=vX.Y.Z`).
  Rerunning the old run's failed jobs is refused.
- No release started: `gh workflow run release-on-merge.yml -f pr=<n>`, or
  `gh workflow run release.yml -f tag=vX.Y.Z` when the tag exists.
- Tag creation refused: run the commands the job log prints.
- Real failure: delete the tag (`git push --delete origin vX.Y.Z`); the fix ships as the next
  chapter (patch plus 1).

**No *silent* auto-update — P119 adds a real one, gated on an explicit click.** SPEC.md defers
*silent* auto-update past v1 (§1's deferred list, §3's app-identity line); a user-initiated
install/update, run through `scripts/install.sh`, is not that. macOS's own silent auto-update
also requires a signed and notarized app, which §6 still defers. `verify-packaging.sh` keeps
re-asserting the absence of the silent kind:

- **S1** — no `electron-updater`/`update-electron-app` dependency in `package.json`.
- **S2** — no updater code in `apps/` or `packages/` (there has been no `src/` since P3's
  restructure and P58f's `src/engine/` deletion). Source only (P724): text files, with `bin`,
  `dist`, `dist-mobile`, `node_modules` and `bindings` excluded, same as S10.
- **S5** — `package.json`'s `package` script still runs `scripts/package-app.sh`, so the shipped `.dmg` always has
  something to upload; it fails if the entry point is swapped for something that could publish.

P29 added three more static checks, guarding §2.1/§2.2's own findings against regressing:

- **S6** — `frontend/dist/assets/*.js` (when it exists) does not carry the Playwright debug-hook
  identifiers (`__kiraCount`, `__kiraCacheStats`, `__kiraRetention`, `__kiraRetainedBytes`,
  `__kiraTreeConnectionIds`) — the guard against `build:frontend`'s Task fingerprint trap: it keys
  off `frontend`'s own `sources` (excluding `dist`), so `bun run test:ui` (which writes the
  hooks-enabled `build:test` bundle to `dist`) followed by `bun run package` with no intervening
  source edit would otherwise let Task's up-to-date check skip the rebuild and embed the wrong
  bundle. Checked against `frontend/dist` rather than the `.app` bundle so it also runs on Linux
  and before packaging.
- **S7** — `frontend/src/main.ts` assigns no `window.__kira*` outside its
  `if (__KIRA_DEBUG_HOOKS__)` block — the check that would have caught
  `window.__kiraGridEngine` shipping unconditionally, and catches the next hook added the same way.
- **S8** — `apps/kira-space/main.go` calls no `os.Getenv` at all — true since `KIRA_G1_BLANK` was
  deleted. A precise, low-false-positive invariant for the app's own entry point.
- **S10** — no reference under `apps/`, `packages/` or `internal/` to `browser_download_url` or
  `releases/download` or `releases/latest/download` — rescoped by P119 to include `internal/`
  (`appupdate` now lives there). The one allowed hit is `internal/appupdate/checker.go`'s `indexURL`
  (index metadata, never a binary). `scripts/` is deliberately excluded: `scripts/install.sh` is
  the one sanctioned downloader, see below. The scan reads source only (P724): `grep -I` skips
  binaries and `bin`, `dist`, `dist-mobile`, `node_modules`, `bindings` are excluded. After
  `bun run package` the Go binaries in `bin/` embed that `indexURL`; counting them failed v0.3.22's
  release run, which no local or PR run could show (no binary there). S18 covers it.
- **S11** (P119) — the curl installer and its Go counterpart agree on their one shared contract:
  `scripts/install.sh` exists and passes `sh -n`; its line-2 contract marker
  (`# kira-install-contract: 2`) matches `internal/appupdate/install.go`'s own constant;
  `raw.githubusercontent.com` appears exactly once across `apps/`, `packages/`, `internal/`
  (`InstallScriptURL`); `install.sh`'s `ASSET` equals `internal/appupdate`'s `macAsset` (P653); `install.sh`'s `INDEX_ASSET` equals `internal/appupdate`'s `releaseIndexAsset` and `release.yml` names it (P707); `shellcheck` runs against the script when it's on `PATH`.
- **S18** (P724) — self-test of the S10 scan. Builds a tiny `mktemp -d` fixture: `checker.go` with the
  `indexURL` line, fake binaries under `bin/` and a `.app`, plus `dist`, `dist-mobile`,
  `node_modules` and `bindings` files, all carrying a release-download URL. The S10 scan and verdict
  must pass on it, then fail once a `.ts` source file under `apps/` adds a reference. Runs in every
  `verify:packaging`, including the `checks (macOS)` PR job, so the scan is proven before a release.
- **S17** (P707) — `scripts/check-install-resolve.ts` runs `resolve_release` and `download_release` against a
  local fake GitHub (`Bun.serve`; the script's `GH_WEB` and `CURL_PROTO` globals point at it):
  latest, `--tag`, size and sha256 mismatch, malformed or failing index, missing disk image.
- **S13** (P332) — Kira Space's two Info plists match `go run ./apps/kira-space/tools/gendoctypes
  --check`: the generated document-type and imported-UTI block equals `internal/filetypes`.

There is no publish provider, no update feed, no `latest-mac.yml`, and no `.blockmap` — the last of
those was an electron-builder differential-update artifact that has no equivalent here, so it is absent
by construction rather than deleted per build.

**P66 (v1.6) added an update-*availability* check; P119 (v1.9) added the install itself, still only
on an explicit click.** A tagged release build fetches `https://github.com/
vlad-cirstean/kira-space/releases/latest/download/kira-space-releases.txt` (P707, the release index;
repo-root `internal/appupdate`, no `gh` CLI dependency — public metadata needs no per-user
credential, and a web redirect has no 60 requests an hour API limit) and, when `internal/releaseline`
finds a step, shows a status-bar item (`internal/bridge/update.go`,
`packages/workbench/src/components/{UpdateAvailableItem,UpdateDialog}.vue`) that opens a modal
dialog with an **Update** button. Clicking it re-checks availability, then `internal/
appupdate.Installer` fetches `scripts/install.sh` fresh from `main` (never bundled), validates its
contract marker, and spawns it detached with `--wait-pid`/`--notify-fd`/`--tag=<target>`; the script and the app hand off
over an fd once the disk image is staged, the app quits, and the script swaps the bundle into
`/Applications` and reopens it. **Nothing downloads or installs without that click** — S10/S11
above are what keep the app-code half of that true; `scripts/install.sh` itself is the one
sanctioned exception, run by the user's own action. A dev/test build (`buildinfo.Version` one of
`0.0.0`/`0.0.0-dev`/`0.0.0-unknown`) makes no request and refuses `InstallUpdate` outright. And
because `release.yml` publishes the release only after every gate and asset check passed (step 3
above), a release is visible to this check from the moment it is published. It goes through a draft
first, and the check skips drafts and prereleases, so a failed run never shows up.

**Updates step one minor at a time (P653, P931).** The target is the last patch of the running minor when
newer, else the last release of the next minor that has one. Every patch of a minor carries the migrations from the
previous minor's last patch, so the next minor's `.0` is never a required stop. A release counts only when it is published, not a prerelease, plain `vX.Y.Z`, and its
`kira-space-macos-arm64.dmg` is uploaded and non-empty. The app passes the target to `install.sh
--tag=`; without `--tag` the script installs the newest release, which is the clean-install path.

**The release index (P707).** Every non-prerelease publish uploads `kira-space-releases.txt`
(`# kira-release-index 1`, then one `<tag> <asset> <size> sha256:<hex>` line per eligible release,
built by `internal/releaseline.FormatIndex`). `install.sh` and the app read it from
`releases/latest/download/`, which is never a draft or prerelease, and download the image from
`releases/download/<tag>/`; neither calls `api.github.com`, so shared-IP rate limits no longer break
install or update. Readers reject any malformed line, duplicate, other header or file over 1 MiB.
The index is a publish-time snapshot: change draft or prerelease flags only by deleting a release,
never by editing them after publish. `--tag` of a tag not in the index dies with `not a published
release`. Retention can leave a deleted intermediate listed until the next publish; `--tag` of it dies
with `not a published release (its disk image is gone, HTTP 404)`. Step targets (each minor's last release) are always kept. Updaters before v0.4.2 stepped into a minor at its first
release, so retention also keeps the first release of each minor up to v0.4.
Last patch holds a minor's migrations, so an old install must pass through it.

**Release retention (P653, P656).** `release-retention.yml` deletes releases the updater no longer
needs, whole, with their assets, so the repository does not keep every DMG. It keeps: each minor's
last release (the updater's step target: published, platform asset uploaded), the first such release of each minor up
to v0.4 (the target of updaters before v0.4.2), the 5 newest releases of the current minor, and the `/releases/latest` release. Git tags,
drafts, prereleases and `/releases/latest` are never touched; a deleted release's tag stays. The only
endpoint it deletes through is `releases/{id}`; the TSV is `release id, tag`; a 404 on delete counts as
already deleted. Selection is Go (`scripts/releaseretention`, sharing `internal/releaseline` with the
updater and the release index). Triggers: `workflow_run` after a successful `Release`, a daily schedule as fallback (the plan
is idempotent), and `workflow_dispatch` with `dry_run` (default `true`). Unattended runs only delete when the repository variable
`RELEASE_RETENTION` is `apply`; otherwise they dry-run. Each decision is logged to the job summary.

**What a future *silent* auto-update (no click at all) would require, in order:** code signing and
notarization (SPEC.md §1/§3), then a SPEC.md scope change reversing "no silent auto-update", then an
update feed and background-updater wiring — P119's click-triggered install is a deliberately
different, smaller thing than this.

**Whether the release workflow has actually run:** yes, by tag push since v0.2.x. The dispatch path
first runs at the v0.2.12 merge.

**The DB compatibility suite and the adapter matrix run on every PR (P614), outside `bun run test:go`.**
`scripts/db-compat.sh` (`bun run test:compat`, P16) runs the same per-engine conformance packages
against each kind's oldest and newest supported server image, sixteen (kind, min|max) pairs —
deliberately outside `bun run test:go`. The `db-compat` jobs of `pr.yml` (min and max in parallel)
run it on every PR; it used to run only at release, and the standalone `db-compat.yml` is long gone.
A one-off single-kind/extreme run during adapter work uses `bun run
test:compat -- --only <kind> --min|--max` locally. `scripts/test-matrix.sh` (P25's complete
auth/config tier) is the same shape and made the same move: the `test-matrix` jobs of `pr.yml` — see
`docs/architecture/testing.md`'s own note on it.

**P19's `actions/{checkout,setup-go,upload-artifact}` bumps to `@v7` across `pr.yml` and
`release.yml`, together with P20's rerouting of all three inline binding-generation blocks through
`sh scripts/setup.sh`, spent several phases staged under
`p1{6,9}-pending-ci-workflow/`** plan folders (v1.1, `docs/HISTORY.md`) because the sessions that wrote them had GitHub
push access without the `workflow` OAuth scope, which GitHub requires for any commit touching
`.github/workflows/*.yml`. A session with that scope applied them; both staging directories are
gone.

### Repository settings (user-applied)

1. Ruleset "Protected branches" (`refs/heads/main`): add **Require status checks to pass**, source
   GitHub Actions. Add these checks: `checks (macOS)`, `checks (Linux)`, `ui (Linux)`,
   `ui-extra (Linux)`, `visual (Linux)`, `go (Linux)`, `go-containers (Linux)`,
   `test-matrix (Linux)`, `db-compat (Linux)`, `rust (Linux)`, `ui-gpui (Linux)`,
   `gpui-window (Linux)`, `app (macOS)`, `app-stage (Linux)`. Each matrix job (ui shards, ui-gpui shards, go shards, test-matrix groups,
   db-compat min/max) gates through its aggregate; never list leg names or `go-split (Linux)`. Leave "Require branches to be up to date" off: one chapter PR at a time, a stale base is rare, and a forced rebase would rerun full CI. Keep the
   squash-only and PR rules. **Do this before step 2.** With no required checks, auto-merge merges
   the moment it is enabled.
2. Settings, General, Pull Requests: enable **Allow auto-merge**. Squash stays allowed.
3. New branch ruleset "Branch names", enforcement Active. Target: include all branches (`~ALL`),
   exclude `refs/heads/main` and `refs/heads/chapter/v*`. Rule: **Restrict creations**. The
   "Restrict branch names" metadata rule (regex) needs GitHub Enterprise. Use it if the UI offers it:
   `^(main|chapter/v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))$`. Otherwise
   fnmatch cannot express semver, and the hook is the exact check. Existing legacy branches stay
   untouched. Apply after the `chapter/v2.0`, `v2.6`, `v2.8` and `v0.2.10` renames.
4. Leave the "Protected tags" ruleset disabled. Its "Restrict creations" would block the workflow's
   tag. If it is ever enabled, it needs GitHub Actions as a bypass actor.
5. Settings, Actions, General, Workflow permissions: default read stays. Every job declares its own.
   "Allow GitHub Actions to create and approve pull requests" is not needed.
6. Run `gh workflow run release-retention.yml -f dry_run=true`, read the plan in the run summary,
   then set the repository variable `RELEASE_RETENTION=apply` (Settings, Secrets and variables,
   Actions, Variables). Until it is set, unattended runs only dry-run.
