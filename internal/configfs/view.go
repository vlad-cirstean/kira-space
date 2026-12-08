package configfs

import "unicode/utf8"

// ViewProblem is why a file is invalid, as an editor shows it.
type ViewProblem struct {
	Line    int    `json:"line"`
	Message string `json:"message"`
}

// ProblemView is p for an editor; nil for nil.
func ProblemView(p *Problem) *ViewProblem {
	if p == nil {
		return nil
	}
	return &ViewProblem{Line: p.Line, Message: p.Message}
}

// FileView is one file as an editor opens it. Editable is false, Text empty and Hash the loaded
// bytes' hash when the file is unreadable, has a bad name or is not valid UTF-8: a save would
// write U+FFFD-replaced text.
type FileView struct {
	File     string       `json:"file"`
	Path     string       `json:"path"`
	Text     string       `json:"text"`
	Hash     string       `json:"hash"`
	Problem  *ViewProblem `json:"problem"`
	LastGood bool         `json:"lastGood"`
	Editable bool         `json:"editable"`
}

// View loads file and its editor view; ok is false as for Get.
func (f *Folder[T]) View(file string) (FileView, bool) {
	e, ok := f.Get(file)
	if !ok {
		return FileView{}, false
	}
	return f.ViewOf(e), true
}

// ViewOf is e's editor view; it reads the text again.
func (f *Folder[T]) ViewOf(e Entry[T]) FileView {
	v := FileView{File: e.File, Path: e.Path, Hash: e.Hash, Problem: ProblemView(e.Problem), LastGood: e.Problem != nil && e.Value != nil}
	src, hash, err := f.Read(e.File)
	if err != nil || !utf8.Valid(src) {
		return v
	}
	v.Text, v.Hash, v.Editable = string(src), hash, true
	return v
}
