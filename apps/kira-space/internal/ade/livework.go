package ade

// BeginQuit ends the board's context ahead of Close: a prepare script that ends after this leaves
// its row running for the next start to settle, however its child ended.
func (b *TaskBoard) BeginQuit() { b.cancel() }
