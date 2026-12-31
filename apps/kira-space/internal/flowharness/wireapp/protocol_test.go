package wireapp_test

import (
	"bytes"
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

func TestBadDocumentIsRefused(t *testing.T) {
	replace := func(old, new string) wireapp.Opt {
		return wireapp.WithDocumentBytes(func(b []byte) []byte { return bytes.Replace(b, []byte(old), []byte(new), 1) })
	}
	for name, c := range map[string]struct {
		opt   wireapp.Opt
		field string
	}{
		"unknown field": {replace(`"version"`, `"nope":1,"version"`), "nope"},
		"unknown name":  {wireapp.WithOptions(func(d *testopts.Document) { d.Agents.Providers = []string{"nope"} }), "agents.providers"},
		"version":       {wireapp.WithOptions(func(d *testopts.Document) { d.Version = 2 }), "version"},
		"broken":        {wireapp.WithDocumentBytes(func([]byte) []byte { return []byte("{") }), "document"},
		"missing file":  {wireapp.WithEnv("KIRA_TEST_OPTIONS", "/nonexistent/options.json"), "file"},
	} {
		t.Run(name, func(t *testing.T) {
			app, refusal := wireapp.NewRefused(t, c.opt)
			if refusal.Code != 2 || !strings.Contains(refusal.Stderr, "KIRA_TEST_OPTIONS: ") || !strings.Contains(refusal.Stderr, c.field) {
				t.Fatalf("exit %d, stderr:\n%s", refusal.Code, refusal.Stderr)
			}
			if _, err := os.Stat(filepath.Join(app.SpaceHome, "kira.db")); !errors.Is(err, os.ErrNotExist) {
				t.Fatalf("a database was left: %v", err)
			}
		})
	}
}

// watched tells when the backend gives up a held listing.
type watched struct {
	*fakehost.Forge
	gaveUp chan struct{}
}

func (w watched) Open(ctx context.Context, r githost.Repo) ([]githost.ChangeRequest, fakehost.Status) {
	items, status := w.Forge.Open(ctx, r)
	if ctx.Err() != nil {
		select {
		case w.gaveUp <- struct{}{}:
		default:
		}
	}
	return items, status
}

func TestHeldCodeHostCancel(t *testing.T) {
	forge := watched{fakehost.New(), make(chan struct{}, 1)}
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh())
	gs, repoID := forgeRepo(t, app, app.OpenGitStream())
	release := forge.Hold()
	defer release()
	cancel := gs.Fire("branch.resolveChangeRequest", gitrpc.BranchResolveChangeRequestParams{RepoID: repoID, Branch: "feat/a"})
	time.Sleep(500 * time.Millisecond)
	cancel()
	select {
	case <-forge.gaveUp:
	case <-time.After(effectWait):
		t.Fatal("the backend kept the held call")
	}
	release()
	var got gitrpc.ChangeRequestLookup
	gs.MustRequest("branch.resolveChangeRequest", gitrpc.BranchResolveChangeRequestParams{RepoID: repoID, Branch: "feat/a"}, &got)
	if got.Kind != "ok" {
		t.Fatalf("lookup after a cancelled one: %+v", got)
	}
}

func TestReleaseTwiceAndQuitHolding(t *testing.T) {
	app := wireapp.New(t)
	repo := app.NewRepo("held")
	repo.Commit("init", map[string]string{"a.txt": "a\n"})
	grant := must[testseam.Grant](t)(app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: "s"}))
	for range 2 {
		if err := app.Test.Release(ctx, testseam.HoldArgs{ID: grant.ID}); err != nil {
			t.Fatal(err)
		}
	}
	must[testseam.Grant](t)(app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: "open"}))
	must[testseam.HoldArgs](t)(app.Test.HoldRepoWrite(ctx, testseam.HoldRepoWriteArgs{Dir: repo.Dir}))
	app.Quit(t)
}

func TestTwoBackendsAtOnce(t *testing.T) {
	var seen [2]string
	var apps [2]*wireapp.App
	var ids [2]string
	for i := range apps {
		apps[i] = wireapp.New(t)
		ids[i] = sqliteConn(t, apps[i])
	}
	for i, app := range apps {
		grant := must[testseam.Grant](t)(app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: "s"}))
		seen[i] = query(t, app.DbTools(grant), ids[i], "select 1", "read")
		if seen[i] == "" {
			t.Fatalf("backend %d answered nothing", i)
		}
		if out := query(t, app.DbTools(grant), ids[1-i], "select 1", "read"); out == seen[i] {
			t.Fatalf("backend %d serves the other's connection: %s", i, out)
		}
	}
}

// The backend has to let the key open again once it was released.
func TestWindowlessGitStreamReleasesTheRepo(t *testing.T) {
	app := wireapp.New(t)
	gs, repoID := forgeRepo(t, app, app.OpenGitStreamFor("nowindow"))
	gs.Close()
	again := app.OpenGitStreamFor("nowindow")
	if err := again.Request("refs.list", gitrpc.RefsListParams{RepoID: repoID}, nil); err == nil {
		t.Fatal("the repository is still open on the key")
	}
	forgeRepo(t, app, again)
}

func TestNormalBuildHasNoTestService(t *testing.T) {
	bin := filepath.Join(t.TempDir(), "kira-backend")
	build := exec.Command("go", "build", "-tags", "server", "-o", bin,
		"github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-backend")
	if out, err := build.CombinedOutput(); err != nil {
		t.Fatalf("build: %v\n%s", err, out)
	}
	t.Setenv(wireapp.EnvBackend, bin)
	app := wireapp.New(t)
	err := app.Test.ClockAdvance(ctx, testseam.ClockAdvanceArgs{Clock: testseam.ClockScheduler, Ms: 1})
	var ie *ipcerr.Error
	if !errors.As(err, &ie) || ie.Code != "E_UNKNOWN_METHOD" {
		t.Fatalf("ClockAdvance on a normal build: %v", err)
	}
}
