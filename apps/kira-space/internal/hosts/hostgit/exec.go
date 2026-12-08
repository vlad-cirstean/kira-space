package hostgit

import (
	"context"
	"errors"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// ErrTruncated means the runner cut git's output at its cap.
var ErrTruncated = errors.New("hostgit: git output over the runner cap")

// Raw runs one GitExec and returns the runner's answer whatever git's exit status.
func (e Exec) Raw(ctx context.Context, dir string, args, env []string) (*proto.GitResult, error) {
	conn, err := e.Link.Conn(ctx, e.HostID)
	if err != nil {
		return nil, err
	}
	res, err := conn.GitExec(ctx, proto.GitExec{Dir: dir, Args: args, Env: env})
	if err != nil {
		return nil, err
	}
	if res.Truncated {
		return res, ErrTruncated
	}
	return res, nil
}
