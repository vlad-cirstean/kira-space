package wireapp

// The checking helpers the flow packages share. flows:compare reads this file as part of each
// package, so a check here counts for the tests that call it.

import (
	"context"
	"encoding/base64"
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
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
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
			if len(recs) == 0 {
				t.Fatalf("op %s did not finish", opID)
			}
			t.Fatalf("op %s did not finish; rows: %+v", opID, recs)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

// DBBytes is every byte of the app's databases, WAL included, for secret leak checks.
func (a *App) DBBytes(t testing.TB) []byte {
	t.Helper()
	var all []byte
	err := filepath.WalkDir(a.SpaceHome, func(p string, d os.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		if name := filepath.Base(p); strings.HasPrefix(name, "kira.db") || strings.HasPrefix(name, "data.db") {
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

// WaitFor fails the test unless cond holds within 10 s; what names the awaited thing.
func (a *App) WaitFor(t testing.TB, what string, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for !cond() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out waiting for %s", what)
		}
		time.Sleep(10 * time.Millisecond)
	}
}

// TerminalOutput returns the decoded output and exit of one session, recorded on channel since
// mark for window.
func (a *App) TerminalOutput(t testing.TB, mark int, channel, window, id string) (text string, exited bool, code int) {
	t.Helper()
	var sb strings.Builder
	for _, ev := range a.Events.Since(mark, channel) {
		var te terminal.Event
		ev.Decode(t, &te)
		if te.TerminalID != id || ev.Window != window {
			continue
		}
		if te.Data != "" {
			raw, err := base64.StdEncoding.DecodeString(te.Data)
			if err != nil {
				t.Fatalf("terminal %s data: %v", id, err)
			}
			sb.Write(raw)
		}
		if te.Exited {
			exited = true
			if te.ExitCode != nil {
				code = *te.ExitCode
			}
		}
	}
	return sb.String(), exited, code
}
