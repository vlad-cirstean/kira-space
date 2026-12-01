package execcmd

import "context"

// Recorder runs one command under an Operations panel row.
type Recorder interface {
	Record(ctx context.Context, command string, fn func(context.Context) error) error
}
