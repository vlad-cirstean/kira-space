package harness

// ContextKeeper is the optional role of a provider whose resumed conversation keeps its starting
// context, not the current file, feeding only the editor's note.
type ContextKeeper interface {
	KeepsContextOnResume() bool
}

func KeepsContextOnResume(p Provider) bool {
	k, ok := p.(ContextKeeper)
	return ok && k.KeepsContextOnResume()
}
