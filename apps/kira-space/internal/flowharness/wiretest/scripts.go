// Package wiretest is what a wire flow test needs the app's data formats for: it imports core
// code for those alone, never the app, so wireapp stays free of both.
package wiretest

import (
	"encoding/json"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	wireconfigfs "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	wirescripts "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/scripts/scriptstest"
)

// Update replaces the config of run id with fields by editing its file, as a user does; a text
// that fails validation fails the test.
func Update(t testing.TB, bound *api.CustomScriptsService, id string, fields wirescripts.CustomScriptFields) wirescripts.CustomScript {
	t.Helper()
	core, err := convert[scripts.CustomScriptFields](fields)
	if err != nil {
		t.Fatal(err)
	}
	return must[wirescripts.CustomScript](t, scriptstest.Update(t, service{bound}, id, core))
}

// SetSecrets saves (string) or clears (nil) secret param values of run id.
func SetSecrets(t testing.TB, bound *api.CustomScriptsService, id string, values map[string]*string) wirescripts.CustomScript {
	t.Helper()
	return must[wirescripts.CustomScript](t, scriptstest.SetSecrets(t, service{bound}, id, values))
}

// convert reads v as T over JSON: both sides of the wire encode the same.
func convert[T any](v any) (T, error) {
	var out T
	raw, err := json.Marshal(v)
	if err != nil {
		return out, err
	}
	err = json.Unmarshal(raw, &out)
	return out, err
}

func must[T any](t testing.TB, v any) T {
	t.Helper()
	out, err := convert[T](v)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// relay is one bound call with its argument and result converted.
func relay[A, R, WA, WR any](call func(WA) (WR, error), args A) (R, error) {
	var out R
	in, err := convert[WA](args)
	if err != nil {
		return out, err
	}
	res, err := call(in)
	if err != nil {
		return out, err
	}
	return convert[R](res)
}

// service is the wire service as scriptstest takes it.
type service struct{ s *api.CustomScriptsService }

func (s service) List() (scripts.Snapshot, error) {
	snap, err := s.s.List()
	if err != nil {
		return scripts.Snapshot{}, err
	}
	return convert[scripts.Snapshot](snap)
}

func (s service) File(args scripts.FileArgs) (scripts.FileView, error) {
	return relay[scripts.FileArgs, scripts.FileView, wirescripts.FileArgs, wirescripts.FileView](s.s.File, args)
}

func (s service) SaveFile(args scripts.SaveFileArgs) (scripts.FileView, error) {
	return relay[scripts.SaveFileArgs, scripts.FileView, wirescripts.SaveFileArgs, wirescripts.FileView](s.s.SaveFile, args)
}

func (s service) SetSecrets(args scripts.SetSecretsArgs) (scripts.CustomScript, error) {
	return relay[scripts.SetSecretsArgs, scripts.CustomScript, wirescripts.SetSecretsArgs, wirescripts.CustomScript](s.s.SetSecrets, args)
}

func (s service) Form(args scripts.FormArgs) (configfs.FormResult, error) {
	return relay[scripts.FormArgs, configfs.FormResult, wirescripts.FormArgs, wireconfigfs.FormResult](s.s.Form, args)
}
