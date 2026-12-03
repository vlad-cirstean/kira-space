package terminal

import (
	"bufio"
	"os"
	"os/user"
	"strings"
)

var (
	TermProgram        = "Kira"
	TermProgramVersion = ""
)

// No dscl/getent subprocess — a fallback shell is not worth a spawn.
func loginShell() string {
	if s := os.Getenv("SHELL"); s != "" {
		if info, err := os.Stat(s); err == nil && !info.IsDir() && info.Mode()&0o111 != 0 {
			return s
		}
	}
	if u, err := user.Current(); err == nil && u.Username != "" {
		if s := passwdShell(u.Username); s != "" {
			return s
		}
	}
	return "/bin/sh"
}

func passwdShell(username string) string {
	f, err := os.Open("/etc/passwd")
	if err != nil {
		return ""
	}
	defer f.Close()

	scanner := bufio.NewScanner(f)
	for scanner.Scan() {
		fields := strings.Split(scanner.Text(), ":")
		if len(fields) >= 7 && fields[0] == username {
			return fields[6]
		}
	}
	return ""
}

func sessionEnv() []string {
	env := []string{
		"TERM=xterm-256color",
		"COLORTERM=truecolor",
		"TERM_PROGRAM=" + TermProgram,
		"TERM_PROGRAM_VERSION=" + TermProgramVersion,
	}
	// Claude Code picks 3 rows per wheel report for VS Code's xterm.js but cannot tell this
	// xterm.js from a native terminal (xterm 6.0.0 answers no XTVERSION), so it falls back to 1. An
	// explicit user value wins.
	if _, ok := os.LookupEnv("CLAUDE_CODE_SCROLL_SPEED"); !ok {
		env = append(env, "CLAUDE_CODE_SCROLL_SPEED=3")
	}
	return env
}
