package dbmcpflow

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

// A `> FILE` takes the response only once the review lets it go: a denied or abandoned hold leaves no file,
// since the file would hand the agent what the owner withheld.
func TestExecRedirectWaitsForReview(t *testing.T) {
	f := newFixture(t)
	srv, _, envID := f.execSetup(t, "127.0.0.1", false)
	f.allowCurl(t)
	f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	sess, release := f.studioSession(t, "curl-redirect-review")
	defer release()
	to := func(name string) map[string]any {
		args := execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", hdr("Authorization", "Bearer {{token}}"))+" > "+name)
		args["effect"] = "write"
		return args
	}
	path := func(name string) string { return filepath.Join(f.app.Work, name) }

	h := f.startExecHeld(t, sess, to("held.json"))
	if _, err := os.Stat(path("held.json")); err == nil {
		t.Fatal("held.json exists while the response is held")
	}
	if res := f.finish(t, h, false); !res.IsError {
		t.Fatalf("denied review = %s, want a refusal", text(res))
	}
	if _, err := os.Stat(path("held.json")); err == nil {
		t.Fatal("held.json exists after the review was denied")
	}

	h = f.startExecHeld(t, sess, to("released.json"))
	if res := f.finish(t, h, true); res.IsError {
		t.Fatalf("released review = %s", text(res))
	}
	if got, err := os.ReadFile(path("released.json")); err != nil || !strings.Contains(string(got), "/echo") {
		t.Fatalf("released.json = %q (%v), want the response body after the release", got, err)
	}
}
