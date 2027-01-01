package wireapp

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
)

// ImportRepo imports the repository at dir.
func (a *App) ImportRepo(t testing.TB, dir string) model.CodeRepo {
	t.Helper()
	rec, err := a.W.CodeWorkspace.ImportRepo(context.Background(), bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// CloneWithMain returns a clone at dir of a fresh bare remote with one commit on main.
func (a *App) CloneWithMain(dir string) (*rig.Repo, *rig.Bare) {
	name := filepath.Base(dir)
	bare := a.NewBare(name + "-remote")
	seed := a.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

// AdeRepo returns the ADE's record of one code repository.
func (a *App) AdeRepo(t testing.TB, codeRepoID string) adewire.Repo {
	t.Helper()
	res, err := a.W.AdeTask.Repos(context.Background())
	if err != nil {
		t.Fatalf("Repos: %v", err)
	}
	for _, r := range res.Repos {
		if r.CodeRepoID == codeRepoID {
			return r
		}
	}
	t.Fatalf("Repos has no %s", codeRepoID)
	return adewire.Repo{}
}

// WaitOp returns the op-log row of opID once it left "running".
func (a *App) WaitOp(t testing.TB, opID string) oplog.Record {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for {
		recs, err := a.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
		if err != nil {
			t.Fatalf("Ops.Recent: %v", err)
		}
		for _, r := range recs {
			if r.ID == opID && r.Status != "running" {
				return r
			}
		}
		if time.Now().After(deadline) {
			t.Fatalf("op %s did not finish; rows: %+v", opID, recs)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

// DBBytes is every byte of the app database, WAL included, for secret leak checks.
func (a *App) DBBytes(t testing.TB) []byte {
	t.Helper()
	var all []byte
	err := filepath.WalkDir(a.SpaceHome, func(p string, d os.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		if strings.HasPrefix(filepath.Base(p), "kira.db") {
			b, rerr := os.ReadFile(p)
			if rerr != nil {
				return rerr
			}
			all = append(all, b...)
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(all) == 0 {
		t.Fatalf("no kira.db files under %s", a.SpaceHome)
	}
	return all
}
