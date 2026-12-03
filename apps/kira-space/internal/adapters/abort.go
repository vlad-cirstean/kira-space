package adapters

import "context"

// RunWithAbortRace runs issue on a context detached from ctx, on its own goroutine, returning when it
// settles or ctx is done. A local cancel must not touch server-side work: context-native drivers would race
// their cancellation against the explicit kill. release runs once when issue settles, so a later
// Cancel(opID) still finds its tracked id. sqlite inverts this: sqlite3_interrupt on ctx.Done() is its only
// cancellation, via an adapter-owned context.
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
