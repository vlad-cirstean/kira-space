package appflow_test

import (
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/releaseline"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	updateAsset  = "test.dmg"
	updateDigest = "sha256:0000000000000000000000000000000000000000000000000000000000000000"
)

func updateRelease(tag string, edit func(*releaseline.Release)) releaseline.Release {
	r := releaseline.Release{Tag: tag, Assets: []releaseline.Asset{{ID: 1, Name: updateAsset, State: "uploaded", Size: 10, Digest: updateDigest}}}
	if edit != nil {
		edit(&r)
	}
	return r
}

// indexServer serves rels as the release index (draft, prerelease and asset-less rows drop out), or
// what failWith writes.
func indexServer(t *testing.T, rels []releaseline.Release, failWith func(http.ResponseWriter)) *httptest.Server {
	t.Helper()
	body, err := releaseline.FormatIndex(rels, updateAsset, "")
	if err != nil {
		t.Fatal(err)
	}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if failWith != nil {
			failWith(w)
			return
		}
		_, _ = w.Write([]byte(body))
	}))
	t.Cleanup(srv.Close)
	return srv
}

func updateChecker(srv *httptest.Server, running string) wireapp.Opt {
	return wireapp.WithOptions(func(d *testopts.Document) {
		d.Update = testopts.Update{Running: running, Server: srv.URL, Asset: updateAsset}
	})
}

func TestUpdateStepsOneMinorAtATime(t *testing.T) {
	srv := indexServer(t, []releaseline.Release{
		updateRelease("v0.6.0-rc.1", func(r *releaseline.Release) { r.Prerelease = true }),
		updateRelease("v0.5.1", nil),
		updateRelease("v0.5.0", func(r *releaseline.Release) { r.Draft = true }),
		updateRelease("v0.4.4", func(r *releaseline.Release) { r.Assets = nil }),
		updateRelease("v0.4.3", nil),
		updateRelease("v0.4.2", nil),
		updateRelease("v0.4.1", nil),
		updateRelease("v0.4.0", nil),
		updateRelease("v0.3.14", nil),
		updateRelease("v0.3.9", nil),
	}, nil)

	// Each running version is a fresh process: a new checker, as after a relaunch.
	for _, tc := range []struct{ running, target string }{
		{"0.3.9", "0.3.14"},
		{"0.3.14", "0.4.3"},
		{"0.4.0", "0.4.3"},
		{"0.4.3", "0.5.1"},
		{"0.5.1", ""},
	} {
		app := wireapp.New(t, updateChecker(srv, tc.running))
		st, err := app.W.Update.Status(ctx)
		if err != nil {
			t.Fatal(err)
		}
		if st.CurrentVersion != tc.running || st.TargetVersion != tc.target || st.UpdateAvailable != (tc.target != "") || st.NewestVersion != "0.5.1" {
			t.Fatalf("running %s: status %+v, want target %q, newest 0.5.1", tc.running, st, tc.target)
		}
	}
}

func TestUpdateCheckFailsClosed(t *testing.T) {
	rels := []releaseline.Release{updateRelease("v0.4.0", nil), updateRelease("v0.3.14", nil), updateRelease("v0.3.9", nil)}
	var ie *ipcerr.Error

	srv := indexServer(t, rels, func(w http.ResponseWriter) { w.WriteHeader(http.StatusInternalServerError) })
	app := wireapp.New(t, updateChecker(srv, "0.3.9"))
	if _, err := app.W.Update.Check(ctx); !errors.As(err, &ie) || ie.Code != "E_UNAVAILABLE" {
		t.Fatalf("Check with a failing index = %v, want E_UNAVAILABLE", err)
	}
	if st, _ := app.W.Update.Status(ctx); st.UpdateAvailable {
		t.Fatalf("Status after a failed check offers %+v, want no update", st)
	}

	srv = indexServer(t, rels, func(w http.ResponseWriter) { _, _ = w.Write([]byte("<html>not an index</html>")) })
	app = wireapp.New(t, updateChecker(srv, "0.3.9"))
	if _, err := app.W.Update.Check(ctx); !errors.As(err, &ie) || ie.Code != "E_UNAVAILABLE" {
		t.Fatalf("Check with a malformed index = %v, want E_UNAVAILABLE", err)
	}

	srv = indexServer(t, rels, func(w http.ResponseWriter) {
		w.Header().Set("X-RateLimit-Remaining", "0")
		w.WriteHeader(http.StatusForbidden)
	})
	app = wireapp.New(t, updateChecker(srv, "0.3.9"))
	if _, err := app.W.Update.Check(ctx); !errors.As(err, &ie) || ie.Message != "Couldn’t check for updates (rate limited)." {
		t.Fatalf("Check when rate limited = %v, want the rate limited message", err)
	}
}

func TestUpdateRefusedInDevBuild(t *testing.T) {
	app := wireapp.New(t)
	st, err := app.W.Update.Status(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if st.UpdateAvailable {
		t.Fatalf("dev build reports an update: %+v", st)
	}
	if err := app.W.Update.InstallUpdate(ctx); err == nil {
		t.Fatal("InstallUpdate succeeded in a dev build")
	}
	if err := app.W.Update.CancelInstall(); err != nil {
		t.Fatalf("CancelInstall with nothing installing: %v", err)
	}
}

func TestCheckForUpdatesRefusedInDevBuild(t *testing.T) {
	app := wireapp.New(t)
	var ie *ipcerr.Error
	if _, err := app.W.Update.Check(ctx); !errors.As(err, &ie) || ie.Code != "E_CONFLICT" || ie.Message != "Updates are available only in release builds." {
		t.Fatalf("Check in a dev build = %v, want the coded notRelease error", err)
	}
}

// The installer waits for the app's process, so the app quits once the bundle is staged and the
// installer goes on without it.
func TestInstallerOutlivesApp(t *testing.T) {
	dir := t.TempDir()
	goOn, done := filepath.Join(dir, "go"), filepath.Join(dir, "done")
	script := fmt.Sprintf("#!/bin/sh\n# kira-install-contract: 2\nprintf 'staged v0.4.0\\n' >&3\nexec 3>&-\n"+
		"while [ ! -e %q ]; do sleep 0.1; done\n: > %q\n", goOn, done)
	scripts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = io.WriteString(w, script)
	}))
	t.Cleanup(scripts.Close)
	index := indexServer(t, []releaseline.Release{updateRelease("v0.4.0", nil)}, nil)

	app := wireapp.New(t, wireapp.WithOptions(func(d *testopts.Document) {
		d.Update = testopts.Update{Running: "0.3.9", Server: index.URL, Asset: updateAsset, Script: scripts.URL}
	}))
	app.ExpectQuit(t)
	if err := app.W.Update.InstallUpdate(ctx); err != nil {
		t.Fatalf("InstallUpdate: %v", err)
	}
	app.WaitExit(t)
	if err := os.WriteFile(goOn, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 10*time.Second, func() bool {
		_, err := os.Stat(done)
		return err == nil
	})
}
