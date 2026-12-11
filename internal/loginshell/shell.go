// Package loginshell picks the user shell and builds the argv that runs one script text through it.
package loginshell

import (
	"os"
	"path/filepath"
	"strings"
)

// DefaultShell is the fallback when $SHELL is unset, not absolute or not executable; never given
// "-l".
const DefaultShell = "/bin/sh"

func IsExecutableFile(path string) bool {
	info, err := os.Stat(path)
	if err != nil || info.IsDir() {
		return false
	}
	return info.Mode()&0o111 != 0
}

// ResolveShell takes an absolute, executable $SHELL with the login flag, else DefaultShell; a login
// shell resolves npm and Homebrew.
func ResolveShell(getenv func(string) string, isExecutable func(string) bool) (shell string, loginShell bool) {
	sh := getenv("SHELL")
	if sh != "" && filepath.IsAbs(sh) && isExecutable(sh) {
		return sh, true
	}
	return DefaultShell, false
}

// BuildArgv is the safety-critical argv table: scriptText travels as one verbatim element, never
// joined into a string (TestBuildArgv_Golden pins it).
func BuildArgv(shell string, loginShell bool, scriptText string) []string {
	if loginShell {
		return []string{shell, "-l", "-c", scriptText}
	}
	return []string{shell, "-c", scriptText}
}

// Quote wraps s as one word that bash, zsh, sh and fish read alike. Inside single quotes fish
// treats a backslash as an escape, POSIX shells do not. So each quote and each backslash leaves
// the quoting and is written escaped (\' and \\), which every one of them reads literally.
func Quote(s string) string {
	r := strings.NewReplacer("'", `'\''`, `\`, `'\\'`)
	return "'" + r.Replace(s) + "'"
}
