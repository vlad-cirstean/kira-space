#!/bin/sh
# Source checks, then artifact checks (A1, A6, A7 on the .app; A4, N3 on the .dmg), which run only
# when the artifact is present, else print "skipped" and pass.
# Usage: scripts/verify-packaging.sh [--bundle]
#   --bundle  artifact checks only; fails when there is neither a stage tree nor an app
set -eu

BUNDLE_ONLY=0
case "${1:-}" in
  '') ;;
  --bundle) BUNDLE_ONLY=1 ;;
  *) echo "usage: verify-packaging.sh [--bundle]" >&2; exit 2 ;;
esac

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

# Text only a test build holds: the options document's variable and a `Test` call.
TEST_BUILD_RE='KIRA_TEST_OPTIONS|Test\.ClockAdvance'

# test_build_hits <dir>...: programs, and any other file, holding test build text.
test_build_hits() {
  grep -rlaE -- "$TEST_BUILD_RE" "$@" 2>/dev/null || true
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

  _hits="$(test_build_hits "$_app/Contents/MacOS" "$_app/Contents/Resources/runner")"
  [ -z "$_hits" ] || fail "test build in the bundle" "$_hits"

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
  note "skipped A1/A6/A7 — \"$APP\" not present (run 'bun run package' first)"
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

  # A6: minos 26.0 and SDK >= 26 on every binary; a smaller SDK fails on CI (macos-26), a note
  # locally.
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

  check_bundle "$APP" release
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

finish() {
  if [ "$FAILED" = "1" ]; then
    echo "verify-packaging: FAILED — see above" >&2
    exit 1
  fi
  echo "verify-packaging: all checks passed"
  exit 0
}

if [ "$BUNDLE_ONLY" = 1 ]; then
  [ -d "$STAGE_APP" ] || [ -d "$APP" ] ||
    fail "no bundle" "--bundle found neither \"$STAGE_APP\" nor \"$APP\""
  finish
fi

# Source-only recursive grep: text files only (-I skips Go binaries in bin/, which embed
# checker.go's indexURL), no build or vendor dirs.
source_grep() {
  _re="$1"
  shift
  grep -rnIE --exclude-dir=node_modules --exclude-dir=bin \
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

# The shipped entry points read no environment switch: a dev or debug branch there ships to users.
ENTRY_GO="apps/kira-space/cmd/kira-backend/main.go"
ENTRY_RS="apps/kira-space-gpui/crates/kira-app/src/main.rs"

# entry_env_hits: prints each environment read in the entry points, or the file that is gone.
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
    apps/kira-space/dist-mobile packages/p/node_modules/x
  echo '	indexURL = RepoURL + "/releases/latest/download/" + releaseIndexAsset' >internal/appupdate/checker.go
  for f in "apps/kira-space/bin/Kira Space" "apps/kira-space/bin/Kira Space.app/Contents/MacOS/Kira Space"; do
    printf '\317\372\355\376\0\0\0https://github.com/o/r/releases/latest/download/x\0' >"$f"
  done
  for f in apps/kira-space/dist-mobile/m.js packages/p/node_modules/x/i.js; do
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

T1_DIR="$(mktemp -d)"
printf '\317\372\355\376\0KIRA_TEST_OPTIONS\0' >"$T1_DIR/options"
printf '\177ELF\0Test.ClockAdvance\0' >"$T1_DIR/calls"
printf '\177ELF\0KIRA_SPACE_HOME\0ClockAdvance\0' >"$T1_DIR/clean"
T1_GOT="$(test_build_hits "$T1_DIR" | sed 's|.*/||' | sort | tr '\n' ' ')"
rm -rf "$T1_DIR"
[ "$T1_GOT" = "calls options " ] || fail "test build scan self-test" "reported '$T1_GOT', want 'calls options '"

# The packaged backend links no test package, on either platform's packaging tags. Listing needs
# the built phone app the backend embeds.
if command -v go >/dev/null 2>&1; then
  for _pair in linux:production,server darwin:production; do
    if ! _deps="$(GOOS="${_pair%:*}" CGO_ENABLED=1 go list -tags "${_pair#*:}" -deps ./apps/kira-space/cmd/kira-backend)"; then
      fail "test package check" "go list failed for ${_pair%:*} (run 'bun run build:mobile' first)"
      continue
    fi
    _hits="$(printf '%s\n' "$_deps" | grep -E '/(testseam|flowharness|flowtest|sandboxtest)(/|$)' || true)"
    [ -z "$_hits" ] || fail "test package in the packaged backend" "${_pair%:*}: $_hits"
  done
else
  note "skipped the test package check — go not on PATH"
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

# The Info plist carries a generated CFBundleDocumentTypes/UTImportedTypeDeclarations block; the
# generator's --check fails on drift from internal/filetypes.
if command -v go >/dev/null 2>&1; then
  if ! go run ./apps/kira-space/tools/gendoctypes --check; then
    fail "document types out of date" "Kira Space's Info plist differs from internal/filetypes — run 'go run ./apps/kira-space/tools/gendoctypes'"
  fi
else
  note "skipped S13 — go not on PATH"
fi

plist=apps/kira-space/build/darwin/Info.plist
if ! grep -A1 '<key>LSMinimumSystemVersion</key>' "$plist" 2>/dev/null | grep -q '<string>26.0.0</string>'; then
  fail "macOS floor wrong" "$plist LSMinimumSystemVersion is not 26.0.0"
fi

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
plist="apps/$app/build/darwin/Info.plist"
if ! grep -A1 '<key>CFBundleIconName</key>' "$plist" 2>/dev/null | grep -q '<string>appicon-xmas</string>'; then
  fail "icon name missing" "$plist CFBundleIconName is not appicon-xmas (P349)"
fi

if command -v shellcheck >/dev/null 2>&1; then
  if ! shellcheck -s sh scripts/install.sh; then
    fail "shellcheck failed" "shellcheck -s sh scripts/install.sh reported issues — see above"
  fi
else
  note "skipped shellcheck on scripts/install.sh — shellcheck not on PATH"
fi

finish
