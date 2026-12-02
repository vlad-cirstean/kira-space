package cliprobe

import (
	"os"
	"os/exec"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// Locator resolves a candidate CLI binary without running it.
type Locator interface {
	// Locate returns the first usable candidate and every path considered, in probe order.
	// configured, when set, is tried first; a CLI without a path setting passes "".
	Locate(configured string) (path string, probed []string, found bool)
}

// PathLocator probes the configured path, then PATH, then absolute Candidates.
type PathLocator struct {
	Name       string
	Candidates []string
	LookPath   func(string) (string, error)      // nil: exec.LookPath
	Stat       func(string) (os.FileInfo, error) // nil: os.Stat
}

// NewPathLocator returns a PathLocator over the real LookPath and Stat.
func NewPathLocator(name string, candidates ...string) PathLocator {
	return PathLocator{Name: name, Candidates: candidates}
}

// HomebrewPaths are the Homebrew install locations of name; a Finder-launched app has no Homebrew on PATH.
func HomebrewPaths(name string) []string {
	return []string{filepath.Join("/opt/homebrew/bin", name), filepath.Join("/usr/local/bin", name)}
}

func (l PathLocator) Locate(configured string) (string, []string, bool) {
	lookPath, stat := l.LookPath, l.Stat
	if lookPath == nil {
		lookPath = exec.LookPath
	}
	if stat == nil {
		stat = os.Stat
	}
	var probed []string
	if configured != "" {
		probed = append(probed, configured)
		if toolexec.IsExecutable(stat, configured) {
			return configured, probed, true
		}
	}
	path, more, found := toolexec.Locate(lookPath, stat, l.Name, l.Candidates)
	return path, append(probed, more...), found
}
