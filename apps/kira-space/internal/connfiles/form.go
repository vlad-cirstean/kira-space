package connfiles

import "github.com/kirathecat/kira-studio/internal/configfs"

// Form applies the form's edits to the draft text as YAML node edits and decodes it by connection
// file rules; nothing is written.
func (l *Loader) Form(file, text string, edits []configfs.Edit) configfs.FormResult {
	return configfs.Form(l.folder.Decode, file, []byte(text), edits)
}
