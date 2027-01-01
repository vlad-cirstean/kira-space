package gitflow_test

import (
	"context"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	flowrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// credentialEntry waits for the one git-credential popup and returns it.
func credentialEntry(t *testing.T, app *wireapp.App) prompts.Routed {
	t.Helper()
	var got prompts.Routed
	testx.WaitUntil(t, wait, func() bool {
		all, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range all {
			if p.Kind == prompts.KindGitCredential {
				got = p
				return true
			}
		}
		return false
	})
	return got
}

func noCredentialEntry(t *testing.T, app *wireapp.App) {
	t.Helper()
	testx.WaitUntil(t, wait, func() bool {
		all, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range all {
			if p.Kind == prompts.KindGitCredential {
				return false
			}
		}
		return true
	})
}

// credentialRemote clones a bare remote behind basic auth (ana, s3cret). The user name is in the
// origin URL, so git asks for the password only.
func credentialRemote(t *testing.T, app *wireapp.App) *flowrig.Repo {
	t.Helper()
	seed := app.NewRepo("seed")
	seed.Commit("base", map[string]string{"a.txt": "a\n"})
	bare := app.NewBare("remote")
	bare.PushFrom(seed)
	url, _ := flowrig.SmartHTTP(t, app.Work, "ana", "s3cret")
	local := bare.Clone(filepath.Join(app.Work, "local"))
	local.Git("remote", "set-url", "origin", strings.Replace(url, "http://", "http://ana@", 1)+"/remote.git")
	return local
}

// retryFetch fetches on s until no other connection holds the op slot, then yields that result.
func retryFetch(s *wirestream.GitStream, repoID string) <-chan gitsession.RemoteOpResult {
	res := make(chan gitsession.RemoteOpResult, 1)
	go func() {
		// The deadline ends the loop once the test is gone; the last result is sent either way.
		deadline := time.Now().Add(2 * wait)
		for {
			var got gitsession.RemoteOpResult
			_ = s.Request("remote.run", gitrpc.RemoteRunParams{RepoID: repoID, RemoteOpParams: fetchOp}, &got)
			if got.Error == nil || got.Error.Kind != "OperationInProgress" || time.Now().After(deadline) {
				res <- got
				return
			}
			time.Sleep(20 * time.Millisecond)
		}
	}()
	return res
}

func TestCredentialRoutes(t *testing.T) {
	app := wireapp.New(t)
	app.SeedWindows("w1", "w2")
	// A focused target window gets no notification.
	app.Focus.Blur()
	const noteID = "prompt:git-credential"
	notified := func() bool {
		return slices.ContainsFunc(app.Notifications.Shown(), func(n hostcall.Notification) bool { return n.ID == noteID })
	}

	local := credentialRemote(t, app)
	rec, err := app.W.CodeWorkspace.ImportRepo(context.Background(), bridge.CodeWorkspaceImportArgs{Path: local.Dir})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.CreateTask(context.Background(), adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}}); err != nil {
		t.Fatal(err)
	}

	// The ADE board has no window behind it: the popup goes to the main window.
	done := refreshOnce(app)
	e := credentialEntry(t, app)
	if e.Origin != "" || e.Target != "w1" || !strings.Contains(e.Title, "Git needs a credential") {
		t.Fatalf("board entry = %+v, want generic origin targeted at w1", e)
	}
	testx.WaitUntil(t, wait, notified)
	app.Contract(t, "git-credential-route", "PromptsService.List#credential", e, flowtest.Mask("createdAt", "id", "ref"))
	answerLogin(t, app, "ana", "s3cret")
	<-done
	noCredentialEntry(t, app)
	testx.WaitUntil(t, wait, func() bool { return slices.Contains(app.Notifications.Cleared(), noteID) })

	// A native stream opened by window w2 raises the popup in w2, wherever the main window is.
	s := app.OpenGitStreamFor("w2")
	id := openOn(t, s, local.Dir).RepoID
	s.Fire("remote.run", gitrpc.RemoteRunParams{RepoID: id, RemoteOpParams: fetchOp})
	e = credentialEntry(t, app)
	if e.Origin != "w2" || e.Target != "w2" {
		t.Fatalf("stream entry = %+v, want origin and target w2", e)
	}
	// Closing the window mid-prompt withdraws the popup.
	app.WindowMgr.Close(t, "w2")
	noCredentialEntry(t, app)
	testx.WaitUntil(t, wait, func() bool { return len(app.W.GitCredential.Pending()) == 0 })
	s.Close()

	// A key with no window raises the popup in the main window.
	s = app.OpenGitStreamFor("w3")
	id = openOn(t, s, local.Dir).RepoID
	retryFetch(s, id)
	e = credentialEntry(t, app)
	if e.Origin != "w3" || e.Target != "w1" {
		t.Fatalf("windowless entry = %+v, want origin w3 targeted at w1", e)
	}

	// Closing the connection mid-prompt withdraws the popup.
	s.Close()
	noCredentialEntry(t, app)
	testx.WaitUntil(t, wait, func() bool { return len(app.W.GitCredential.Pending()) == 0 })

	// An answered prompt closes its popup; the op slot frees when the first connection drops, so
	// the fetch retries.
	s2 := app.OpenGitStreamFor("w1")
	id = openOn(t, s2, local.Dir).RepoID
	res := retryFetch(s2, id)
	e = credentialEntry(t, app)
	if e.Origin != "w1" {
		t.Fatalf("second stream entry = %+v", e)
	}
	answerLogin(t, app, "ana", "s3cret")
	select {
	case got := <-res:
		if got.Error != nil {
			t.Fatalf("answered fetch = %+v", got.Error)
		}
	case <-time.After(wait):
		t.Fatal("the answered fetch never finished")
	}
	noCredentialEntry(t, app)
}
