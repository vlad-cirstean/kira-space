package harness

import (
	"context"
	"errors"
	"io"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// ErrDetached is the error of a Spawner whose child outlives this process: the caller left, the
// child runs on and a later Follow reattaches. It is not a failure of the run.
var ErrDetached = errors.New("harness: the child keeps running without this process")

// PromptMax keeps a prompt, which travels in the start frame of a runner session, well inside the
// 1 MiB frame limit with the environment beside it; a longer one runs on this process.
const PromptMax = 512 << 10

// Spawner runs one headless child to its end. Opts carries argv's environment, stdin, line writers,
// timeout and stop grace; the result is procgroup.RunSession's.
type Spawner interface {
	Run(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error)
}

// Reattachable is a Spawner whose child survives this process. Run returns ErrDetached when the
// caller is told to leave; Follow joins a child an earlier life started and runs it to its end.
type Reattachable interface {
	Spawner
	Follow(ctx context.Context, o procgroup.Opts) (procgroup.Exit, error)
}

// LocalSpawner runs the child as this process's own, in its own session.
type LocalSpawner struct{}

func (LocalSpawner) Run(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error) {
	return procgroup.RunSession(ctx, argv, o)
}

// FlushWriter is a line writer that holds a partial last line until Flush.
type FlushWriter interface {
	io.Writer
	Flush()
}

// Streamer is a provider that turns a headless run's raw output into Handler callbacks without
// running the process, so a reattached run reads like a started one. The caller flushes both.
type Streamer interface {
	Streams(h Handler) (stdout, stderr FlushWriter)
}

// StreamerOf returns p's Streamer role.
func StreamerOf(p Provider) (Streamer, bool) {
	s, ok := p.(Streamer)
	return s, ok
}
