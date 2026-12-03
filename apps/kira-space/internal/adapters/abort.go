package adapters

import "context"

// RunWithAbortRace runs issue on a detached context and returns on settle or ctx done: a local cancel must
// not race the driver's own cancellation against the explicit kill. release runs once when issue settles.
// sqlite inverts this (sqlite3_interrupt on ctx.Done()).
func RunWithAbortRace[T any](ctx context.Context, release func(), issue func(context.Context) (T, error)) (T, error) {
	type result struct {
		value T
		err   error
	}
	done := make(chan result, 1)
	go func() {
		v, err := issue(context.WithoutCancel(ctx))
		done <- result{value: v, err: err}
		release()
	}()

	select {
	case r := <-done:
		return r.value, r.err
	case <-ctx.Done():
		var zero T
		return zero, CheckCancelled(ctx)
	}
}
