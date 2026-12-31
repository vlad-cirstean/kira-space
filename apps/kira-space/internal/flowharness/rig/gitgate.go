package rig

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

// gitGateScript logs and holds worktree add and remove. Repo name is the basename of the -C
// directory (or the cwd).
const gitGateScript = `#!/bin/sh
real=%q
dir=%q
repo=$(basename "$PWD")
sub=
rest=
skip=
for a in "$@"; do
  if [ -n "$skip" ]; then
    if [ "$skip" = C ]; then repo=$(basename "$a"); fi
    skip=
    continue
  fi
  case "$a" in
    -C) skip=C; continue ;;
    -c) skip=c; continue ;;
    -*) continue ;;
  esac
  if [ -z "$sub" ]; then sub=$a; continue; fi
  rest=$a
  break
done
if [ "$sub" = worktree ] && { [ "$rest" = add ] || [ "$rest" = remove ]; }; then
  echo "start $repo $rest" >> "$dir/log"
  n=0
  while [ ! -e "$dir/release" ]; do
    n=$((n+1))
    if [ $n -gt 600 ]; then echo "gate timeout" >&2; exit 97; fi
    sleep 0.05
  done
  echo "end $repo $rest" >> "$dir/log"
  if [ "$rest" = remove ] && [ -e "$dir/fail-$repo" ]; then echo "fatal: injected failure" >&2; exit 1; fi
fi
exec "$real" "$@"
`

// writeGitGate puts the git wrapper into binDir.
func writeGitGate(t testing.TB, binDir, dir string) {
	t.Helper()
	real, err := exec.LookPath("git")
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "log"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	script := fmt.Sprintf(gitGateScript, real, dir)
	if err := os.WriteFile(filepath.Join(binDir, "git"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
}
