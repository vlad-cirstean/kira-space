package agentrunner

import (
	"os"
	"path/filepath"
	"runtime"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Bundled finds the kira-runner shipped with this build: Contents/Resources/runner/<os>-<arch> in
// a macOS bundle, runner/<os>-<arch> beside the executable elsewhere.
func Bundled() (string, bool) { return BundledFor(runtime.GOOS, runtime.GOARCH) }

// BundledFor is Bundled for another target: the Linux runner a Docker host copies in.
func BundledFor(goos, goarch string) (string, bool) {
	exe, err := os.Executable()
	if err != nil {
		return "", false
	}
	dir := filepath.Dir(exe)
	sub := filepath.Join("runner", goos+"-"+goarch, "kira-runner")
	for _, c := range []string{filepath.Join(dir, "..", "Resources", sub), filepath.Join(dir, sub)} {
		if st, err := fileservice.Host().Stat(c); err == nil && !st.Dir {
			return c, true
		}
	}
	return "", false
}
