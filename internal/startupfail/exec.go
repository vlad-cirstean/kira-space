package startupfail

import (
	"bytes"
	"context"
	"os"
	"os/exec"
	"strings"
	"syscall"
)

func realLookPath(name string) (string, error)  { return exec.LookPath(name) }
func realStat(path string) (os.FileInfo, error) { return os.Stat(path) }

func realGetenv(key string) string { return os.Getenv(key) }

// realRun is the argv-only spawn — toolexec's argv-only run (the house precedent) adapted to also
// carry stdin bytes (pbcopy reads its clipboard payload on stdin) and return stdout as a string
// (present() needs to read which button `display alert` returned).
func realRun(ctx context.Context, path string, args []string, stdin []byte) (string, error) {
	cmd := exec.CommandContext(ctx, path, args...)
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Env = os.Environ()
	cmd.WaitDelay = gracefulStopDelay
	if len(stdin) > 0 {
		cmd.Stdin = bytes.NewReader(stdin)
	}

	var stdout bytes.Buffer
	cmd.Stdout = &stdout
	err := cmd.Run()
	return strings.TrimSpace(stdout.String()), err
}
