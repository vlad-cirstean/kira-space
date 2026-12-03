package adapters

import "context"

// RunWithAbortRace runs issue detached from ctx so a local cancel cannot race the explicit kill. sqlite
// inverts it.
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
