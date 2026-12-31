// Package toolout reads the whole output of go and git for the measuring tools.
package toolout

import (
	"context"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// limit is far above a type check's package list or the flow tests' archive.
const limit = 256 << 20

// Read runs name in dir and returns its standard output, also next to the error of a failed run.
// env nil is the caller's environment.
func Read(dir string, env []string, name string, args ...string) ([]byte, error) {
	out, err := toolexec.RunIOTail(context.Background(), name, args, dir, env, nil, limit)
	if err != nil {
		return out.Stdout, fmt.Errorf("%s %s: %w", name, strings.Join(args, " "), err)
	}
	if out.Truncated {
		return nil, fmt.Errorf("%s %s: output is over %d bytes", name, strings.Join(args, " "), limit)
	}
	return out.Stdout, nil
}
