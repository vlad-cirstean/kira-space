package ade

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"runtime/debug"
)

// joinOp runs fn once per key at a time; its ctx keeps the first caller's values, not its cancel; a
// panic is an error.
func joinOp[T any](ctx context.Context, b *TaskBoard, key string, fn func(ctx context.Context) (T, error)) (T, error) {
	ch := b.ops.DoChan(key, func() (any, error) {
		if !b.track() {
			return nil, errBoardClosed
		}
		defer b.untrack()
		work, cancel := context.WithCancel(context.WithoutCancel(ctx))
		defer cancel()
		stop := context.AfterFunc(b.ctx, cancel)
		defer stop()
		return runRecovered(key, func() (any, error) { return fn(work) })
	})
	select {
	case r := <-ch:
		v, _ := r.Val.(T)
		return v, r.Err
	case <-ctx.Done():
		var zero T
		return zero, ctx.Err()
	}
}

// runRecovered runs fn, turning a panic into an error naming the op.
func runRecovered(op string, fn func() (any, error)) (v any, err error) {
	defer func() {
		if r := recover(); r != nil {
			slog.Error("ade: operation panicked", "scope", "ade", "op", op, "panic", r, "stack", string(debug.Stack()))
			v, err = nil, fmt.Errorf("ade: %s failed unexpectedly", op)
		}
	}()
	return fn()
}

// opKey names a user operation by kind and every input that changes its outcome; different inputs
// never join.
func opKey(kind string, in any) string {
	raw, err := json.Marshal(in)
	if err != nil {
		return kind + ":" + err.Error() // unmarshalable input never matches another call
	}
	return kind + ":" + string(raw)
}
