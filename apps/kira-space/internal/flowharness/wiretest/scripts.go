// Package wiretest is what a wire flow test needs the app's data formats for: it edits files and
// reads the database as a user of the app would, never through the app's code.
package wiretest

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	wirescripts "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// Update replaces the config of run id with fields by editing its file, as a user does; a text
// that fails validation fails the test.
func Update(t testing.TB, bound *api.CustomScriptsService, id string, fields wirescripts.CustomScriptFields) wirescripts.CustomScript {
	t.Helper()
	file := id + wirescripts.FileExt
	cur, err := bound.File(wirescripts.FileArgs{File: file})
	if err != nil {
		t.Fatalf("read run file %s: %v", file, err)
	}
	text, err := configfs.RenderYAML(runFileOf(fields), runFileHeader)
	if err != nil {
		t.Fatalf("render run file %s: %v", file, err)
	}
	v, err := bound.SaveFile(wirescripts.SaveFileArgs{File: file, Text: string(text), BaseHash: cur.Hash})
	if err != nil {
		t.Fatalf("save run file %s: %v", file, err)
	}
	if v.Problem != nil {
		t.Fatalf("run file %s is invalid: line %d: %s", file, v.Problem.Line, v.Problem.Message)
	}
	snap, err := bound.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range snap.Scripts {
		if s.ID == id {
			return s
		}
	}
	t.Fatalf("run %s is not listed after the save", id)
	return wirescripts.CustomScript{}
}

// SetSecrets saves (string) or clears (nil) secret param values of run id.
func SetSecrets(t testing.TB, bound *api.CustomScriptsService, id string, values map[string]*string) wirescripts.CustomScript {
	t.Helper()
	rec, err := bound.SetSecrets(wirescripts.SetSecretsArgs{ID: id, Values: values})
	if err != nil {
		t.Fatalf("set secrets of %s: %v", id, err)
	}
	return rec
}
