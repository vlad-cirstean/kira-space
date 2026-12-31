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

// BriefFiler is the optional role of a provider that cannot take the session brief as a hook
// answer and reads it from a file at launch instead.
type BriefFiler interface {
	TakesBriefFile() bool
}

func TakesBriefFile(p Provider) bool {
	f, ok := p.(BriefFiler)
	return ok && f.TakesBriefFile()
}
