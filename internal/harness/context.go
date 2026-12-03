package harness

// ContextKeeper is the optional role of a provider whose resumed conversation keeps its starting
// context rather than the current file. Feeds only the editor's note.
type ContextKeeper interface {
	KeepsContextOnResume() bool
}

func KeepsContextOnResume(p Provider) bool {
	k, ok := p.(ContextKeeper)
	return ok && k.KeepsContextOnResume()
}
