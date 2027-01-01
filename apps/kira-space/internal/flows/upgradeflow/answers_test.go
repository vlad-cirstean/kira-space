package upgradeflow_test

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	bridge "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// The recorded answers hold the invented rows of the homes; KIRA_CONTRACT=write records them.
func TestUpgradeAnswers(t *testing.T) {
	for _, tag := range []string{"v0.3.40", "v0.4.9"} {
		t.Run(tag, func(t *testing.T) {
			app := wireapp.New(t)
			h := staged(t, app.Dirs, tag)
			app.CrashTo(h.Snapshot)
			record := func(key string, got any, err error) {
				t.Helper()
				if err != nil {
					t.Fatalf("%s: %v", key, err)
				}
				flowtest.Contract(t, "testdata/answers", tag, key, got,
					flowtest.Replace(app.Work, "<work>"), flowtest.Replace(app.SpaceHome, "<space>"),
					flowtest.Replace(app.Home, "<home>"), flowtest.Replace(app.Root, "<tmp>"),
					// Times move with the day the home is unpacked, and versions hash them.
					flowtest.Mask("orderRev", "createdAt", "updatedAt", "addedAt", "startedAt", "finishedAt", "lastActiveAt",
						"lastMessageAt", "lastToolAt", "repliedAt", "at", "since", "checkedAt", "syncedAt", "mergedAt",
						"sentAt", "deliveredAt", "version", "fetchedAt", "usedAt", "day"))
			}

			board, err := app.W.AdeTask.Board(context.Background())
			record("AdeTaskService.Board", board, err)
			connections, err := app.W.Connections.List()
			record("ConnectionsService.List", connections, err)
			collections, err := app.W.Collections.List()
			record("CollectionsService.List", collections, err)
			settings, err := app.W.Settings.GetAll()
			record("SettingsService.GetAll", settings, err)
			runs, err := app.W.ScriptRuns.List(scriptruns.ListArgs{Limit: 50})
			record("ScriptRunsService.List", runs, err)

			for _, c := range connections {
				if c.Name == "Sample Postgres" {
					got := app.W.Connections.Reveal(bridge.ConnectionsRevealArgs{ID: c.ID, Confirmed: true})
					record("ConnectionsService.Reveal", got, nil)
				}
			}

			git := app.OpenGitStream()
			var open gitrpc.RepoOpenResult
			git.MustRequest("repo.open", map[string]any{"path": app.Work + "/sample-app"}, &open)
			if open.Repo == nil {
				t.Fatalf("repo.open: %+v", open)
			}
			var comments any
			git.MustRequest("review.comment.list", gitrpc.ReviewCommentListParams{RepoID: open.Repo.RepoID, Branch: "feature/sample"}, &comments)
			record("review.comment.list", comments, nil)
		})
	}
}
