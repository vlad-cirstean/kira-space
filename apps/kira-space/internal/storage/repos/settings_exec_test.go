package repos_test

import (
	"context"
	"errors"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// Save and load both close when the block gives no good verdict.
func TestSettingsExecCheckFailsClosed(t *testing.T) {
	db, err := storage.OpenAt(t.TempDir())
	if err != nil {
		t.Fatalf("storage.OpenAt: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	r := &repos.SettingsRepo{DB: db.DB}
	verdict := func(msg string, err error) func(context.Context, door.ExecSettings) (door.ExecVerdict, error) {
		return func(context.Context, door.ExecSettings) (door.ExecVerdict, error) {
			return door.ExecVerdict{Error: msg}, err
		}
	}
	unknown := "ask"
	patch := model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &[]execrules.Rule{}, ExecUnknown: &unknown}}

	r.CheckExec = verdict("", nil)
	if _, err := r.Set(patch); err != nil {
		t.Fatalf("Set with a clean verdict: %v", err)
	}
	for name, check := range map[string]func(context.Context, door.ExecSettings) (door.ExecVerdict, error){
		"no check":    nil,
		"check fails": verdict("", errors.New("gone")),
		"bad rules":   verdict("nope", nil),
	} {
		r.CheckExec = check
		if _, err := r.Set(patch); err == nil {
			t.Errorf("%s: Set succeeded", name)
		}
		got, err := r.GetAll()
		if err != nil {
			t.Fatalf("%s: GetAll: %v", name, err)
		}
		if !got.DbMcp.ExecRulesInvalid || got.DbMcp.ExecUnknown != "deny" {
			t.Errorf("%s: invalid = %v, unknown = %q", name, got.DbMcp.ExecRulesInvalid, got.DbMcp.ExecUnknown)
		}
	}
	r.CheckExec = verdict("", nil)
	if got, err := r.GetAll(); err != nil || got.DbMcp.ExecRulesInvalid || got.DbMcp.ExecUnknown != "ask" {
		t.Errorf("clean load = %+v, %v", got.DbMcp, err)
	}
}
