# P967: can cargo-packager replace our packaging?

Checked 2026-12-26: `cargo-packager` 0.11.8 (newest release) and its `main` at `45928aa`. macOS app, DMG and signing
code is the same in both, bar one `&`.

## Verdict

- **It works for building the `.app` tree.** Proven here, on Linux too. P967's reason for declining it is wrong: it
  ships our `Info.plist`, `Assets.car` and runners, and stages the same tree on Linux.
- **It does not replace signing or the DMG at today's quality.** Its ad hoc signing forces hardened runtime. Its DMG
  loses the window layout on GitHub Actions unless we override `CI`, and cannot set icon size.
- **It saves little.** Go builds, runners, `actool` and `verify-packaging.sh` all stay ours. It covers about 5 copy
  lines, 17 version-stamp lines (if we accept its build number), `mkdmg` (46 lines) and `sign-bundle.sh` (54 lines).
- **Recommendation: keep ours for 0.4.6.** Look again when we buy a Developer ID: certificate import, notarization and
  stapling are its one real gain. If owner wants it now, take option B below; nothing user-visible is lost.

## Requirements

"Source" is `crates/packager/src/` of 0.11.8. "Tested" means run here on a dummy tree.

| Requirement | Supported | Evidence | Alternative and cost |
|---|---|---|---|
| Our `Info.plist` | Yes | Tested: `macos.info-plist-path` merges over its own; all our keys kept, value for value | Adds 5 keys we lack: `CFBundleDevelopmentRegion` "English", `CFBundleDisplayName`, `CFBundleInfoDictionaryVersion`, `CSResourcesFileMapped`, `LSRequiresCarbon`. Can be overridden, not removed. Look harmless; Mac check |
| Document types | Yes, through our plist | Tested: `CFBundleDocumentTypes`, `UTImportedTypeDeclarations`, `LSHandlerRank` survive | Its own `file-associations` writes extensions, name and role only: no UTIs, no rank. Keep `gendoctypes` |
| Version keys | Partly | Tested: our plist wins, so we still stamp it. Without the keys, short version comes from config and `CFBundleVersion` is a UTC timestamp | Keep the stamp (no loss), or drop it and the build-number check in `verify-packaging.sh` |
| `Assets.car` | Copies, does not compile | Tested: `resources` with `target`. No `actool` call in source | Keep our `actool` block |
| `icons.icns` | Yes | Tested: copied as is | None |
| Second binary in `Contents/MacOS` | Yes | Tested: second `[[binaries]]` entry | Takes the file name as is: `kira-app` must be copied to `Kira Space` first |
| Runners in `Contents/Resources/runner/...` | Yes | Tested: folder mapping keeps paths, bytes and execute bits, ELF and Mach-O | None |
| Keep previous bundle on failure | No | Tested: missing backend gives exit 1, but old `.app` is already deleted and a half tree is left | Point `out-dir` at our temp dir, rename after. Already how our script works |
| Linux stage | Yes for `.app` | Tested. `dmg` on Linux: "WARN ignoring dmg", exit 0 | Never trust exit code for the DMG off macOS. `mkdmg` does write one on Linux |
| Sign inner code first | Yes | Source `app/mod.rs`: finds every Mach-O, sorts deepest first, app last; no `--deep` | None |
| Ad hoc signing as today | No | Source `codesign/macos.rs`: identity `-` passes through, but `--options runtime --timestamp` is always added, no switch | See "Hardened runtime". Or leave `signing-identity` unset and keep `sign-bundle.sh` |
| Backend identifier `com.kirathecat.kira-space.backend` | No | Source: no `--identifier`; `codesign` picks one from the file name | Droppable: 1 check in `verify-packaging.sh`. Ad hoc identity follows the binary hash anyway |
| Sign the DMG | Yes | Source `dmg/mod.rs`: signs image after signed app is inside | None |
| DMG window, positions, background, volume icon | Locally yes, in CI no | Source: when `CI=true` it passes `--skip-jenkins`, which skips the whole Finder layout step | Run it with `CI` unset: needs Finder scripting on the runner, unproven |
| DMG icon size 96, text 12 | No | Source: options not passed; `create-dmg` defaults 128 and 16 | Accept bigger icons and redo positions, or keep `mkdmg` |
| Icon on the `.dmg` file itself | No | No option | Droppable, cosmetic |
| DMG file name | Fixed `Kira Space_<version>_aarch64.dmg` | Source | One `mv` |
| Developer ID, later | Yes | Source: `APPLE_CERTIFICATE` into a temp keychain, hardened runtime, timestamp, entitlements | By hand: a few `codesign` flags plus certificate import in `release.yml` |
| Notarization, later | App only | Source: `notarytool submit --wait`, then staples the `.app`. DMG is signed, not notarized | By hand: `notarytool` and `stapler` on the DMG, which covers both |
| License | OK | Apache-2.0 OR MIT, no paid tier | Build tool only, never shipped |
| Run-time downloads | One, for DMG only | `create-dmg` 1.1.1 (MIT) from GitHub at a pinned commit, no checksum, cached in the user cache dir. Tested: `.app` build downloads nothing | Pre-seed the cache file ourselves, or keep `mkdmg` |
| Maintenance | Mixed | Commits every month since August 2026, by CrabNebula staff and others. No crate release since 2025-11-27. macOS packaging and signing code: last behaviour change September 2025. `main` holds unreleased breaking changes | Pin 0.11.8 |

## Hardened runtime

cargo-packager turns it on for every binary it signs, ad hoc included. Effect on us, from source, not run on a Mac:

- `kira-backend` runs the Postgres parser (`go-pgquery`, used by `internal/adapters/postgres/tablerefs.go`) on `wazero`,
  which writes machine code at run time. Hardened runtime blocks that without an entitlement.
- `wazero` probes first (`executableMmapSupported`) and falls back to its interpreter. So expect slow parsing, no crash.
- Fix: entitlements file with `com.apple.security.cs.allow-unsigned-executable-memory`. cargo-packager gives the same
  entitlements to every binary, shell included.
- **Applies to any Developer ID build, with or without cargo-packager**: notarization demands hardened runtime.

## DMG tool compared

- `mkdmg` (`leaanthony/dmg`) writes the window layout file itself. No Finder, no permission prompt, same result in CI.
- `create-dmg` scripts Finder. On a desktop Mac macOS may ask for Automation permission.
- `create-dmg` also misbehaves when `/Volumes/Kira Space` is already mounted: it detaches the first image `hdiutil info`
  lists, which may be another one.

## Updater

`cargo-packager-updater` 0.2.3: keep `install.sh`. No win.

- Needs a signing key (minisign), a JSON endpoint and a `.app.tar.gz` asset. We have none of these.
- No check of code signature or bundle id. No wait for the running app. `install.sh` does all three.
- Weaker recovery: old app moves to a temp dir that is deleted on return, also when the final move fails.
- Cannot retire `install.sh`: installed 0.4.5 apps fetch and run it.
- Its one plus is a signature on the download. Developer ID would give us that.

## Options

| Option | Change | Lost | Gain |
|---|---|---|---|
| A. Keep ours | None | Nothing | No new tool |
| B. App tree only | `Packager.toml` (about 25 lines), called from `package-app.sh`; `sign-bundle.sh` and `mkdmg` stay | Nothing | Ready for Developer ID. Script loses about 5 lines, 22 if we accept its build number |
| C. Everything it can do | B, plus its signing and DMG; delete `mkdmg` and `sign-bundle.sh` | Icon and text size, `.dmg` file icon, backend identifier, no-Finder CI build | About 100 fewer lines; one entitlements file more |

- B and C add a tool to install in `setup.sh` and CI: 2 min 25 s to build here with `-j 2`, or a cache.
- B hooks: with formats `app` and `dmg` together, `before-each-package-command` runs between them (tested), so our
  signing could slot in there. With `dmg` alone the hook runs before the app exists.
- C is unsafe to pick before a Mac run: signing, DMG and parser speed are all unproven there.

## Tested here

Linux, 0.11.8 from crates.io with `--locked`, outside the repo. Dummy Go binaries for darwin arm64 and Linux, our real
`Info.plist` and `icons.icns`, a fake `Assets.car`.

- `.app` build: tree equals the layout in `P967.md`; runner checksums equal; every executable keeps mode 755.
- Plist merge compared key by key. Build without our plist, to see its defaults.
- `app` plus `dmg`, `dmg` alone, and `--target aarch64-apple-darwin`: DMG skipped with exit 0 each time.
- Hook order. Failure with a missing binary.
- Config quirk: `window-position` is refused, `windowPosition` works; its neighbours accept both forms.

## Not tested

- Anything that needs macOS: `codesign`, hardened runtime effect, `create-dmg`, Finder layout, notarization, app start.
- Real staged binaries. The copy is byte for byte, so the dummy stands in.
- GitHub issue tracker: this session has no API access to that repo. Activity comes from its git log.
