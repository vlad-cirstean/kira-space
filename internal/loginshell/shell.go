// Package loginshell picks the user shell and builds the argv that runs one script text through it.
package loginshell

import (
	"os"
	"path/filepath"
	"strings"
)

// DefaultShell is the fallback when $SHELL is unset, not absolute or not executable. Never given
// "-l": /bin/sh is not asked to be a login shell.
const DefaultShell = "/bin/sh"

// IsExecutableFile reports whether path is a regular file with an execute bit set.
func IsExecutableFile(path string) bool {
	info, err := os.Stat(path)
	if err != nil || info.IsDir() {
		return false
	}
	return info.Mode()&0o111 != 0
}

// ResolveShell takes $SHELL, with the login flag, when it is absolute (no PATH lookup) and passes
// isExecutable; else DefaultShell, no flag. A launchd-launched server may lack $SHELL; a login
// shell resolves npm, pnpm and Homebrew at the cost of profile-sourcing time.
func ResolveShell(getenv func(string) string, isExecutable func(string) bool) (shell string, loginShell bool) {
	sh := getenv("SHELL")
	if sh != "" && filepath.IsAbs(sh) && isExecutable(sh) {
		return sh, true
	}
	return DefaultShell, false
}

// BuildArgv is the safety-critical argv table: scriptText is the last element of a slice built only
// from the shell path and constants, never formatted or joined into a string, so it travels as one
// verbatim argv element (TestBuildArgv_Golden pins it).
func BuildArgv(shell string, loginShell bool, scriptText string) []string {
	if loginShell {
		return []string{shell, "-l", "-c", scriptText}
	}
	return []string{shell, "-c", scriptText}
}

// Quote wraps s in single quotes as one POSIX shell word; an embedded single quote becomes `'\”`.
func Quote(s string) string {
	return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'"
}
