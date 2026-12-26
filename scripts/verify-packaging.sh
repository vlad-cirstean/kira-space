#!/bin/sh
# Artifact checks (A1, A3, A5-A7, N2 on the .app; A4, N3 on the .dmg) run only when present, else
# print "skipped" and pass.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"
cd "$ROOT_DIR"

FAILED=0

fail() {
  echo "verify-packaging: $1 — $2" >&2
  FAILED=1
}

note() {
  echo "verify-packaging: note — $1"
}

# Source-only recursive grep: text files only (-I skips Go binaries in bin/, which embed
# checker.go's indexURL), no build or vendor dirs.
source_grep() {
  _re="$1"
  shift
  grep -rnIE --exclude-dir=node_modules --exclude-dir=bindings --exclude-dir=bin \
    --exclude-dir=dist --exclude-dir=dist-mobile -- "$_re" "$@" 2>/dev/null || true
}

DOWNLOAD_RE='browser_download_url|releases/(latest/)?download'

# s10_hits: release-download references in app sources. Image Dockerfiles under
# hosts/dockerhost/images are exempt: `docker build` runs them with pinned sha256s; the app never
# downloads from them.
s10_hits() {
  source_grep "$DOWNLOAD_RE" apps/ packages/ internal/ |
    grep -v '^apps/kira-space/internal/hosts/dockerhost/images/[^:]*\.Dockerfile:' || true
}

# s10_verdict <hits>: prints why <hits> break S10, nothing when they hold exactly checker.go's
# indexURL.
s10_verdict() {
  case "$1" in
    internal/appupdate/checker.go:*indexURL*) ;;
    *) echo "references a release download outside scripts/install.sh and checker.go's indexURL: $1"; return ;;
  esac
  if [ "$(printf '%s\n' "$1" | grep -c . || true)" -ne 1 ]; then
    echo "expected exactly one release download reference (checker.go's indexURL); got: $1"
  fi
}

# update-and-install still goes through scripts/install.sh on an explicit click; this repo never
# used silent updaters.
if grep -qE '"(electron-updater|update-electron-app)"' package.json; then
  fail "updater dependency present" "package.json references electron-updater/update-electron-app; SPEC.md §1/§3 defer silent auto-update past v1"
fi

if [ -n "$(source_grep 'autoUpdater|electron-updater' apps/ packages/)" ]; then
  fail "updater code present" "apps/ or packages/ references autoUpdater or electron-updater"
fi

# The next three checks read the Wails app's sources and build output; they go when it does.

# build:frontend fingerprints `sources`, not `dist`, or a `package` after `test:ui` (hooks on) with
# no edit would embed the hooks-enabled bundle.
if [ -d apps/kira-space/frontend/dist/assets ]; then
  if grep -lE '__kiraCount|__kiraCacheStats|__kiraRetention|__kiraRetainedBytes|__kiraTreeConnectionIds' \
      apps/kira-space/frontend/dist/assets/*.js >/dev/null 2>&1; then
    fail "debug hooks in packaged bundle" "frontend/dist/assets/*.js carries the Playwright debug hooks — rebuild with 'bun run build', not 'build:test'"
  fi
else
  note "skipped S6 — apps/kira-space/frontend/dist/assets not present (run 'bun run build' first)"
fi

MAIN_TS="apps/kira-space/frontend/src/main.ts"
if [ ! -f "$MAIN_TS" ]; then
  fail "main.ts missing" "$MAIN_TS not found — this check needs updating along with it"
fi
# A file with no window.__kira* assignment needs no gate; any assignment needs the block.
for MAIN_FILE in "$MAIN_TS" apps/kira-space/frontend/src/studio/main.ts; do
  [ -f "$MAIN_FILE" ] || continue
  GATE_LINE="$(grep -n '^if (__KIRA_DEBUG_HOOKS__) {' "$MAIN_FILE" | head -1 | cut -d: -f1)"
  if [ -z "$GATE_LINE" ]; then
    if grep -qE '^[[:space:]]*window\.__kira' "$MAIN_FILE"; then
      fail "no debug-hook gate" "$MAIN_FILE assigns window.__kira* but has no top-level 'if (__KIRA_DEBUG_HOOKS__) {' block"
    fi
    continue
  fi
  UNGATED="$(awk -v gate="$GATE_LINE" '
    NR == gate { in_block = 1; next }
    in_block && $0 == "}" { in_block = 0; next }
    !in_block && /^[[:space:]]*window\.__kira/ { print NR": "$0 }
  ' "$MAIN_FILE")"
  if [ -n "$UNGATED" ]; then
    fail "un-gated debug global" "$MAIN_FILE assigns window.__kira* outside its __KIRA_DEBUG_HOOKS__ gate (block starts at line $GATE_LINE): $UNGATED"
  fi
done

# apps/kira-space/main.go must read no os.Getenv (a past KIRA_G1_BLANK branch is gone): a precise
# entry-point invariant.
MAIN_GO="apps/kira-space/main.go"
if [ -f "$MAIN_GO" ]; then
  if grep -q 'os\.Getenv' "$MAIN_GO"; then
    fail "dev-mode env branch in main.go" "$MAIN_GO calls os.Getenv — the app's own entry point must read no env-driven dev/debug branch"
  fi
else
  fail "main.go missing" "$MAIN_GO not found — this check needs updating along with it"
fi

# The shipped entry points read no environment switch: a dev or debug branch there ships to users.
ENTRY_GO="apps/kira-space/cmd/kira-backend/main.go"
ENTRY_RS="apps/kira-space-gpui/crates/kira-app/src/main.rs"

# entry_env_hits: prints each environment read in the two entry points, or the file that is gone.
entry_env_hits() {
  for _f in "$ENTRY_GO" "$ENTRY_RS"; do
    [ -f "$_f" ] || { echo "$_f not found"; continue; }
    grep -HnE 'os\.(Getenv|LookupEnv|Environ)|env::var' "$_f" || true
  done
}

ENTRY_HITS="$(entry_env_hits)"
if [ -n "$ENTRY_HITS" ]; then
  fail "environment read in an entry point" "$ENTRY_HITS"
fi

ENTRY_DIR="$(mktemp -d)"
ENTRY_RESULT="$(
  cd "$ENTRY_DIR" || exit 1
  mkdir -p "$(dirname "$ENTRY_GO")" "$(dirname "$ENTRY_RS")"
  echo 'func main() {}' >"$ENTRY_GO"
  echo 'fn main() {}' >"$ENTRY_RS"
  [ -z "$(entry_env_hits)" ] || { echo "a clean entry point was reported"; exit 0; }
  echo 'x := os.Getenv("A")' >"$ENTRY_GO"
  [ -n "$(entry_env_hits)" ] || { echo "os.Getenv in main.go went unreported"; exit 0; }
  echo 'func main() {}' >"$ENTRY_GO"
  echo 'let x = std::env::var_os("A");' >"$ENTRY_RS"
  [ -n "$(entry_env_hits)" ] || { echo "env::var_os in main.rs went unreported"; exit 0; }
  rm "$ENTRY_RS"
  [ -n "$(entry_env_hits)" ] || echo "a missing entry point went unreported"
)"
rm -rf "$ENTRY_DIR"
if [ -n "$ENTRY_RESULT" ]; then
  fail "entry point scan self-test" "$ENTRY_RESULT"
fi

# For all app code only scripts/install.sh, run by the explicit Update click, may download; scripts/
# is excluded from this scan.
DOWNLOAD_HITS="$(s10_hits)"
S10_WHY="$(s10_verdict "$DOWNLOAD_HITS")"
if [ -n "$S10_WHY" ]; then
  fail "release asset download present" "apps/, packages/ or internal/ $S10_WHY"
fi

# Local and PR runs have no binary, which hid v0.3.22's failure, so scan a fixture whose fake
# binaries carry the URL.
S18_DIR="$(mktemp -d)"
S18_RESULT="$(
  cd "$S18_DIR" || exit 1
  mkdir -p internal/appupdate "apps/kira-space/bin/Kira Space.app/Contents/MacOS" \
    apps/kira-space/frontend/dist/assets apps/kira-space/dist-mobile \
    packages/p/node_modules/x apps/kira-space/frontend/bindings/b
  echo '	indexURL = RepoURL + "/releases/latest/download/" + releaseIndexAsset' >internal/appupdate/checker.go
  for f in "apps/kira-space/bin/Kira Space" "apps/kira-space/bin/Kira Space.app/Contents/MacOS/Kira Space"; do
    printf '\317\372\355\376\0\0\0https://github.com/o/r/releases/latest/download/x\0' >"$f"
  done
  for f in apps/kira-space/frontend/dist/assets/index.js apps/kira-space/dist-mobile/m.js \
      packages/p/node_modules/x/i.js apps/kira-space/frontend/bindings/b/b.ts; do
    echo 'u = "https://github.com/o/r/releases/download/v1/x"' >"$f"
  done
  WHY="$(s10_verdict "$(s10_hits)")"
  [ -z "$WHY" ] || { echo "build output counted: $WHY"; exit 0; }
  echo 'u = "/releases/download/x"' >apps/kira-space/leak.ts
  WHY="$(s10_verdict "$(s10_hits)")"
  [ -n "$WHY" ] || echo "a source reference in apps/ went unreported"
)"
rm -rf "$S18_DIR"
if [ -n "$S18_RESULT" ]; then
  fail "S10 scan self-test" "$S18_RESULT"
fi

# scripts/install.sh and internal/appupdate/install.go hand off over a fd-3 line and a
# contract-marker comment neither side can drift from silently.
if [ ! -f scripts/install.sh ]; then
  fail "installer script missing" "scripts/install.sh not found"
elif ! sh -n scripts/install.sh; then
  fail "installer script invalid" "sh -n scripts/install.sh failed — see the syntax error above"
fi

SCRIPT_CONTRACT_LINE="$(sed -n '2p' scripts/install.sh 2>/dev/null || true)"
if [ "$SCRIPT_CONTRACT_LINE" != "# kira-install-contract: 2" ]; then
  fail "installer contract marker changed" "scripts/install.sh:2 is '$SCRIPT_CONTRACT_LINE', want '# kira-install-contract: 2'"
fi
GO_CONTRACT_COUNT="$(grep -c 'installContract *= *"# kira-install-contract: 2"' internal/appupdate/install.go 2>/dev/null || true)"
if [ "${GO_CONTRACT_COUNT:-0}" -ne 1 ]; then
  fail "installer contract marker out of sync" "internal/appupdate/install.go's installContract does not match scripts/install.sh's own contract line"
fi

SCRIPT_ASSET="$(sed -n 's/^  ASSET="\([^"]*\)".*/\1/p' scripts/install.sh 2>/dev/null | head -1)"
GO_ASSET="$(sed -n 's/^const macAsset = "\([^"]*\)".*/\1/p' internal/appupdate/version.go 2>/dev/null | head -1)"
if [ -z "$SCRIPT_ASSET" ] || [ "$SCRIPT_ASSET" != "$GO_ASSET" ]; then
  fail "installer asset name out of sync" "scripts/install.sh ASSET ('$SCRIPT_ASSET') != internal/appupdate/version.go macAsset ('$GO_ASSET')"
fi

SCRIPT_INDEX_ASSET="$(sed -n 's/^  INDEX_ASSET="\([^"]*\)".*/\1/p' scripts/install.sh 2>/dev/null | head -1)"
GO_INDEX_ASSET="$(sed -n 's/^const releaseIndexAsset = "\([^"]*\)".*/\1/p' internal/appupdate/version.go 2>/dev/null | head -1)"
if [ -z "$SCRIPT_INDEX_ASSET" ] || [ "$SCRIPT_INDEX_ASSET" != "$GO_INDEX_ASSET" ]; then
  fail "release index name out of sync" "scripts/install.sh INDEX_ASSET ('$SCRIPT_INDEX_ASSET') != internal/appupdate/version.go releaseIndexAsset ('$GO_INDEX_ASSET')"
fi
if ! grep -qF "$GO_INDEX_ASSET" .github/workflows/release.yml 2>/dev/null; then
  fail "release index name out of sync" ".github/workflows/release.yml does not name '$GO_INDEX_ASSET'"
fi

INSTALL_URL_HITS="$(grep -rn 'raw.githubusercontent.com' apps/ packages/ internal/ \
  --include=*.go --include=*.ts --include=*.vue 2>/dev/null || true)"
INSTALL_URL_COUNT="$(printf '%s\n' "$INSTALL_URL_HITS" | grep -c . || true)"
case "$INSTALL_URL_HITS" in
  *"internal/appupdate/install.go"*"/vlad-cirstean/kira-space/main/scripts/install.sh"*) ;;
  *)
    fail "installer URL not pinned as expected" "expected exactly one raw.githubusercontent.com reference, in internal/appupdate/install.go's InstallScriptURL, pointing at /vlad-cirstean/kira-space/main/scripts/install.sh; got: $INSTALL_URL_HITS"
    ;;
esac
if [ "${INSTALL_URL_COUNT:-0}" -ne 1 ]; then
  fail "installer URL referenced more than once" "raw.githubusercontent.com should appear exactly once across apps/, packages/, internal/ (InstallScriptURL only); got $INSTALL_URL_COUNT hits: $INSTALL_URL_HITS"
fi

if ! bun scripts/check-install-resolve.ts; then
  fail "installer resolve drifted" "scripts/install.sh no longer resolves and verifies releases as scripts/check-install-resolve.ts expects"
fi

# Both Info plists carry a generated CFBundleDocumentTypes/UTImportedTypeDeclarations block; the
# generator's --check fails on drift from internal/filetypes.
if command -v go >/dev/null 2>&1; then
  if ! go run ./apps/kira-space/tools/gendoctypes --check; then
    fail "document types out of date" "Kira Space's Info plists differ from internal/filetypes — run 'go run ./apps/kira-space/tools/gendoctypes'"
  fi
else
  note "skipped S13 — go not on PATH"
fi

for plist in apps/kira-space/build/darwin/Info.plist apps/kira-space/build/darwin/Info.dev.plist; do
  if ! grep -A1 '<key>LSMinimumSystemVersion</key>' "$plist" 2>/dev/null | grep -q '<string>26.0.0</string>'; then
    fail "macOS floor wrong" "$plist LSMinimumSystemVersion is not 26.0.0 (P346); re-narrow after regenerating build assets"
  fi
done

app=kira-space
svg="apps/$app/build/appicon-xmas.icon/Assets/kira_icon_vector.svg"
if tr '\n' ' ' <"$svg" | grep -Eq '<clipPath[^>]*>[^<]*<rect[^>]* rx='; then
  fail "icon layer pre-masked" "$svg has a rounded clipPath; the layer must be full-bleed, the system applies the mask (P349)"
fi
if ! grep -q 'matrix(1.242718' "$svg"; then
  fail "icon layer not full-bleed" "$svg lacks the matrix(1.242718 ...) scale that maps the artwork onto the full canvas (P349)"
fi
if command -v jq >/dev/null 2>&1; then
  jq -e '.fill' "apps/$app/build/appicon-xmas.icon/icon.json" >/dev/null 2>&1 || fail "icon fill missing" "apps/$app/build/appicon-xmas.icon/icon.json has no top-level fill (P349)"
elif ! grep -q '"fill"' "apps/$app/build/appicon-xmas.icon/icon.json"; then
  fail "icon fill missing" "apps/$app/build/appicon-xmas.icon/icon.json has no top-level fill (P349)"
fi
for plist in "apps/$app/build/darwin/Info.plist" "apps/$app/build/darwin/Info.dev.plist"; do
  if ! grep -A1 '<key>CFBundleIconName</key>' "$plist" 2>/dev/null | grep -q '<string>appicon-xmas</string>'; then
    fail "icon name missing" "$plist CFBundleIconName is not appicon-xmas (P349)"
  fi
done

if command -v shellcheck >/dev/null 2>&1; then
  if ! shellcheck -s sh scripts/install.sh; then
    fail "shellcheck failed" "shellcheck -s sh scripts/install.sh reported issues — see above"
  fi
else
  note "skipped shellcheck on scripts/install.sh — shellcheck not on PATH"
fi

PACKAGE_SCRIPT="$(sed -n 's/^[[:space:]]*"package": *"\(.*\)",\{0,1\}$/\1/p' package.json | head -1)"
case "$PACKAGE_SCRIPT" in
  # The shipped artifact is the .dmg, so the script must run what builds one.
  *"scripts/package-app.sh"*) ;;
  *) fail "package script changed" "package.json's 'package' script no longer runs scripts/package-app.sh — this check needs updating along with it" ;;
esac
# The GPUI bundle outlives the Wails toolchain, so its script must not call it.
if grep -v '^[[:space:]]*#' scripts/package-app.sh | grep -q 'wails3'; then
  fail "package script uses wails3" "scripts/package-app.sh calls wails3"
fi

# plist_value <plist> <key>: the <string> after the key; works without PlistBuddy.
plist_value() {
  sed -n "/<key>$2<\/key>/{n;s/.*<string>\(.*\)<\/string>.*/\1/p;}" "$1" | head -1
}

# binary_format <file>: macho-arm64, elf-amd64, elf-arm64 or other, from the header bytes.
binary_format() {
  _head="$(od -An -tx1 -N20 "$1" | tr -d ' \n')"
  case "$_head" in
    cffaedfe0c000001*) echo macho-arm64 ;;
    7f454c46????????????????????????????3e00) echo elf-amd64 ;;
    7f454c46????????????????????????????b700) echo elf-arm64 ;;
    *) echo other ;;
  esac
}

# check_bundle <app> <release|stage>: the bundle's contents against config.yml and the source
# Info.plist. A stage tree is unsigned, holds host binaries and may carry the `server` tag.
check_bundle() {
  _app="$1"
  _kind="$2"
  _src=apps/kira-space/build/darwin/Info.plist
  _version="$(sed -n 's/^  version: *"\([^"]*\)".*/\1/p' apps/kira-space/build/config.yml | head -1)"
  _id="$(plist_value "$_src" CFBundleIdentifier)"
  _exe="$(plist_value "$_src" CFBundleExecutable)"
  _plist="$_app/Contents/Info.plist"

  for _key in CFBundleShortVersionString CFBundleVersion; do
    _got="$(plist_value "$_plist" "$_key")"
    [ "$_got" = "$_version" ] || fail "wrong bundle version" "$_app: $_key is '$_got', expected '$_version' (config.yml)"
  done
  [ "$(plist_value "$_plist" CFBundleIdentifier)" = "$_id" ] || fail "wrong bundle identifier" "$_app: CFBundleIdentifier is not '$_id'"
  [ "$(plist_value "$_plist" CFBundleExecutable)" = "$_exe" ] || fail "wrong executable name" "$_app: CFBundleExecutable is not '$_exe'"

  for _bin in "$_app/Contents/MacOS/$_exe" "$_app/Contents/MacOS/kira-backend"; do
    [ -f "$_bin" ] && [ -x "$_bin" ] || fail "binary missing" "$_bin is not an executable file"
  done
  _extra="$(ls -A "$_app/Contents/MacOS" 2>/dev/null | grep -vxF -e "$_exe" -e kira-backend || true)"
  [ -z "$_extra" ] || fail "unexpected binary" "$_app/Contents/MacOS also holds: $_extra"

  for _pair in darwin-arm64:macho-arm64 linux-amd64:elf-amd64 linux-arm64:elf-arm64; do
    _runner="$_app/Contents/Resources/runner/${_pair%:*}/kira-runner"
    if [ ! -f "$_runner" ] || [ ! -x "$_runner" ]; then
      fail "runner missing" "$_runner is not an executable file"
    elif [ "$(binary_format "$_runner")" != "${_pair#*:}" ]; then
      fail "wrong runner format" "$_runner is not ${_pair#*:}"
    fi
  done

  _backend="$_app/Contents/MacOS/kira-backend"
  if [ -x "$_backend" ]; then
    _got="$("$_backend" --version </dev/null 2>/dev/null || echo '')"
    [ "$_got" = "$_version" ] || fail "wrong backend version" "$_backend reports '$_got', expected '$_version'"
    if command -v go >/dev/null 2>&1; then
      _tags="$(go version -m "$_backend" 2>/dev/null | sed -n 's/^[[:space:]]*build[[:space:]]*-tags=//p')"
      # An allow list: a test-only tag, or `server` (no file handlers) in a release, must not ship.
      case "$_kind:$_tags" in
        release:production | stage:production | stage:production,server) ;;
        *) fail "wrong backend build tags" "$_backend: build tags are '$_tags'" ;;
      esac
    else
      note "skipped the backend build tags — go not on PATH"
    fi
  fi

  _kb="$(du -sk "$_app" | awk '{print $1}')"
  [ "$_kb" -lt 307200 ] || fail "bundle too large" "$_app is $((_kb / 1024)) MB, the budget is 300 MB"

  [ "$_kind" = release ] || return 0
  for _bin in "$_app/Contents/MacOS/$_exe" "$_backend"; do
    [ ! -f "$_bin" ] || [ "$(binary_format "$_bin")" = macho-arm64 ] ||
      fail "wrong binary format" "$_bin is not macho-arm64"
  done
  if command -v codesign >/dev/null 2>&1; then
    codesign -dv --verbose=2 "$_backend" 2>&1 | grep -q 'Signature=adhoc' ||
      fail "backend not signed" "$_backend has no ad-hoc signature"
    # Nothing in the app generates machine code at run time.
    for _bin in "$_app/Contents/MacOS/$_exe" "$_backend"; do
      [ -f "$_bin" ] || continue
      if codesign -d --entitlements - "$_bin" 2>&1 |
        grep -q 'com.apple.security.cs.allow-unsigned-executable-memory'; then
        fail "unwanted entitlement" "$_bin carries allow-unsigned-executable-memory"
      fi
    done
  else
    note "skipped the backend signature — codesign not available on this runner"
  fi
}

STAGE_APP="apps/kira-space/bin/stage/Kira Space.app"
if [ -d "$STAGE_APP" ]; then
  check_bundle "$STAGE_APP" stage
else
  note "skipped the stage bundle — run 'sh scripts/package-app.sh --stage' first"
fi

APP="apps/kira-space/bin/Kira Space.app"
DMG="apps/kira-space/bin/Kira Space.dmg"

if [ ! -d "$APP" ]; then
  note "skipped A1/A3/A5/N2 — \"$APP\" not present (run 'bun run package' first)"
else
  # A1: ad-hoc signature.
  if command -v codesign >/dev/null 2>&1; then
    for target in "$APP"; do
      if [ -e "$target" ]; then
        if ! codesign -dv --verbose=2 "$target" 2>&1 | grep -q 'Signature=adhoc'; then
          fail "signature not ad-hoc" "codesign on \"$target\" did not report Signature=adhoc"
        fi
      else
        note "skipped the ad-hoc signature check for \"$target\" — not present"
      fi
    done
  else
    note "skipped A1 — codesign not available on this runner"
  fi

  # A3: bundle identifier.
  if command -v /usr/libexec/PlistBuddy >/dev/null 2>&1; then
    BUNDLE_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist" 2>/dev/null || echo '')"
    if [ "$BUNDLE_ID" != "com.kirathecat.kira-space" ]; then
      fail "wrong bundle identifier" "CFBundleIdentifier is '$BUNDLE_ID', expected com.kirathecat.kira-space"
    fi
  else
    note "skipped A3 — PlistBuddy not available on this runner"
  fi

  if command -v /usr/libexec/PlistBuddy >/dev/null 2>&1; then
    WANT_VERSION="$(sed -n 's/^  version: *"\([^"]*\)".*/\1/p' apps/kira-space/build/config.yml | head -1)"
    GOT_VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist" 2>/dev/null || echo '')"
    if [ "$GOT_VERSION" != "$WANT_VERSION" ]; then
      fail "wrong bundle version" "CFBundleShortVersionString is '$GOT_VERSION', expected '$WANT_VERSION' (apps/kira-space/build/config.yml's info.version)"
    fi
  else
    note "skipped A5 — PlistBuddy not available on this runner"
  fi

  # A6: minos 26.0 and SDK >= 26 on every binary; a smaller SDK fails on CI (macos-26), a note
  # locally. The Wails bundle holds no kira-backend.
  if command -v vtool >/dev/null 2>&1; then
    for _bin in "$APP/Contents/MacOS/Kira Space" "$APP/Contents/MacOS/kira-backend"; do
      [ -f "$_bin" ] || continue
      LINKED_SDK="$(vtool -show-build "$_bin" 2>/dev/null | awk '$1=="sdk"{print $2}')"
      LINKED_MINOS="$(vtool -show-build "$_bin" 2>/dev/null | awk '$1=="minos"{print $2}')"
      if [ "${LINKED_SDK%%.*}" -ge 26 ] 2>/dev/null; then
        if [ "$LINKED_MINOS" != "26.0" ]; then
          fail "linked minos wrong" "linked minos is '$LINKED_MINOS' in $_bin, expected 26.0"
        fi
      elif [ "${CI:-}" = "true" ]; then
        fail "linked SDK too old" "$_bin links SDK '$LINKED_SDK' (< 26), minos '$LINKED_MINOS'; CI runs macos-26"
      else
        note "A6 warning — $_bin links SDK '$LINKED_SDK' (< 26): minos '$LINKED_MINOS', smaller traffic lights; build with Xcode 26+ (CI runs macos-26)"
      fi
    done
  else
    note "skipped A6 — vtool not available on this runner"
  fi

  if [ ! -f "$APP/Contents/Resources/Assets.car" ]; then
    fail "Assets.car missing" "$APP/Contents/Resources/Assets.car not found; actool 26 compiles appicon.icon on macos-26 (P349)"
  fi
  if [ -x /usr/libexec/PlistBuddy ]; then
    if [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIconName' "$APP/Contents/Info.plist" 2>/dev/null || echo '')" != "appicon-xmas" ]; then
      fail "icon name wrong" "CFBundleIconName in $APP is not appicon-xmas (P349)"
    fi
  fi
  if command -v xcrun >/dev/null 2>&1 && xcrun --sdk macosx --find assetutil >/dev/null 2>&1; then
    if ! xcrun --sdk macosx assetutil --info "$APP/Contents/Resources/Assets.car" 2>/dev/null | grep -q '"Name" : "appicon-xmas"'; then
      fail "icon asset missing" "Assets.car in $APP has no appicon-xmas asset (P349)"
    fi
  else
    note "skipped A7 assetutil — xcrun assetutil not available on this runner"
  fi

  if command -v codesign >/dev/null 2>&1; then
    if ! codesign --verify --deep --strict "$APP" >/dev/null 2>&1; then
      fail "bundle does not verify" "codesign --verify --deep --strict \"$APP\" did not exit 0"
    fi
  else
    note "skipped N2 — codesign not available on this runner"
  fi

  # The GPUI bundle: a backend in it, or a package script that must put one there.
  _gpui=""
  [ ! -e "$APP/Contents/MacOS/kira-backend" ] || _gpui=1
  case "$PACKAGE_SCRIPT" in *scripts/package-app.sh*) _gpui=1 ;; esac
  [ -z "$_gpui" ] || check_bundle "$APP" release
fi

if [ ! -f "$DMG" ]; then
  note "skipped A4/N3 — \"$DMG\" not present (run 'bun run package' first)"
elif ! command -v codesign >/dev/null 2>&1; then
  note "skipped A4/N3 — codesign not available on this runner"
else
  # A4: the image carries its own ad-hoc signature, as A1 asserts for the bundle; no --deep, a disk
  # image is a flat file.
  if ! codesign -dv --verbose=2 "$DMG" 2>&1 | grep -q 'Signature=adhoc'; then
    fail "dmg signature not ad-hoc" "codesign on \"$DMG\" did not report Signature=adhoc"
  fi
  # N3: and it verifies.
  if ! codesign --verify --strict "$DMG" >/dev/null 2>&1; then
    fail "dmg does not verify" "codesign --verify --strict \"$DMG\" did not exit 0"
  fi
fi

if [ "$FAILED" = "1" ]; then
  echo "verify-packaging: FAILED — see above" >&2
  exit 1
fi

echo "verify-packaging: all checks passed"
