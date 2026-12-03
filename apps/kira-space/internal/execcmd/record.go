package execcmd

import "context"

// OpNote is what the Operations panel shows for one run.
type OpNote struct {
	// Binary is the registered CLI, or "outside" for a command outside the exec list.
	Binary string
	// Target is the kube or docker context, the gh repo, the git repo or the curl host.
	Target string
	// Command is the masked argv: secret and env references stay names.
	Command string
	// Source labels the caller, shown in the origin column.
	Source string
	// TaskID is the task session that made the call, empty outside one.
	TaskID string
	// Cap bounds the run; the recorder ends it with ErrTimeCap when it passes.
	Cap Cap
}

// Recorder runs one command under an Operations panel row. It ends fn's ctx with ErrStopped when the
// owner presses Stop and with ErrTimeCap when the cap passes; fn reads context.Cause to tell them apart.
type Recorder interface {
	Record(ctx context.Context, note OpNote, fn func(context.Context) error) error
}
