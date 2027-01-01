package upgradeflow_test

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
)

// comments lists the review comments of the sample branch, which opens review.db.
func comments(t *testing.T, app *wireapp.App) string {
	t.Helper()
	git := app.OpenGitStream()
	var open gitrpc.RepoOpenResult
	git.MustRequest("repo.open", map[string]any{"path": app.Work + "/sample-app"}, &open)
	if open.Repo == nil {
		t.Fatalf("repo.open: %+v", open)
	}
	var got json.RawMessage
	git.MustRequest("review.comment.list", gitrpc.ReviewCommentListParams{RepoID: open.Repo.RepoID, Branch: "feature/sample"}, &got)
	if !strings.Contains(string(got), "Done in the sample") {
		t.Errorf("the reply is gone: %s", got)
	}
	var list struct {
		Comments []json.RawMessage `json:"comments"`
	}
	if err := json.Unmarshal(got, &list); err != nil {
		t.Fatal(err)
	}
	out, _ := json.Marshal(list.Comments)
	return string(out)
}

func TestReviewReplies(t *testing.T) {
	app := wireapp.New(t)
	h := staged(t, app.Dirs, "v0.3.40")
	before := read(t, h.Space)
	app.CrashTo(h.Snapshot)
	first := comments(t, app)

	app.Kill(t)
	app.Revive()
	if again := comments(t, app); again != first {
		t.Errorf("after a kill: %s, before it %s", again, first)
	}
	app.Quit(t)

	after := read(t, app.SpaceHome)
	if got, newest := after.Versions["review.db"], oldhome.Latest()["review.db"]; got != newest {
		t.Errorf("review.db is at %d, want %d", got, newest)
	}
	// Listing marks the review session used.
	for key, r := range before.Tables["review_session"].Rows {
		if used := after.Tables["review_session"].Rows[key]["last_used_at"]; used >= r["last_used_at"] {
			r["last_used_at"] = used
		}
	}
	check(t, oldhome.Compare(before, after))
}
