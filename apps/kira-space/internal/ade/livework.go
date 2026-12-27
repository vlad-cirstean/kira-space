package ade

import "context"

// MarkQuit records that the app is quitting, ahead of any teardown: waits on a window end, and a
// restart that fails from here on is not reported.
func (b *TaskBoard) MarkQuit() { b.markQuit() }

// untilQuit is ctx ending also at MarkQuit.
func (b *TaskBoard) untilQuit(ctx context.Context) (context.Context, func()) {
	merged, cancel := context.WithCancel(ctx)
	stop := context.AfterFunc(b.quit, cancel)
	return merged, func() { stop(); cancel() }
}

// BeginQuit ends the board's context ahead of Close: a prepare script that ends after this leaves
// its row running for the next start to settle, however its child ended.
func (b *TaskBoard) BeginQuit() {
	b.MarkQuit()
	b.cancel()
}
