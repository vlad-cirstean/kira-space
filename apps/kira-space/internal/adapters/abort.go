package adapters

import "context"

// RunWithAbortRace runs issue on a context detached from ctx's cancellation, on its own goroutine.
// It returns as soon as the query settles or ctx is done. A local cancel must unblock the caller
// without touching the still-running server-side work: context-native drivers (pgx, go-sql-driver/mysql,
// HTTP, modernc.org/sqlite) would otherwise race their own cancellation against, and often beat, the
// adapter's explicit server-side kill. release runs exactly once, when issue settles (not when ctx
// fires), so a later Cancel(opID) still finds what it tracks (backend pid, thread id, query_id).
// sqlite uses it with the opposite polarity: the op's context never reaches the driver, because
// sqlite3_interrupt on ctx.Done() is its only cancellation; an adapter-owned context takes its place.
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
