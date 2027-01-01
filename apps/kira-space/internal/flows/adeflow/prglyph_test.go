package adeflow_test

import (
	"fmt"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// pull request glyph; contract ade-pr-glyph: tests/ui/ade-v2-pr-glyph.spec.ts serves it as the
// change-request read, keyed by branch name.

// TestChangeRequestGlyphStatus: the board's change-request read carries review, mergeable,
// auto-merge and the comment and review totals beside state and checks, for approved, draft,
// conflicted, merged and closed PRs.
func TestChangeRequestGlyphStatus(t *testing.T) {
	forge := fakehost.New()
	want := map[string]githost.ChangeRequest{
		"feat/webhooks": {
			Number: 212, Title: "Outgoing webhooks", State: "open", ReviewDecision: "APPROVED", ChecksState: "SUCCESS",
			Mergeable: githost.MergeableYes, AutoMerge: true,
		},
		"feat/oauth-login-ui": {Number: 1425, Title: "Login screen UI", State: "draft", ChecksState: "PENDING"},
		"feat/usage-billing": {
			Number: 1427, Title: "Usage-based billing", State: "open", ReviewDecision: "CHANGES_REQUESTED",
			ChecksState: "FAILURE", Mergeable: githost.MergeableConflict, Comments: ptr(3), Reviews: ptr(1),
		},
		"feat/billing-dashboard": {Number: 1433, Title: "Billing dashboard", State: "closed", Comments: ptr(2)},
		"fix/cart-flaky":         {Number: 1431, Title: "Stabilise cart total test", State: "merged"},
	}
	names := []string{"feat/webhooks", "feat/oauth-login-ui", "feat/usage-billing", "fix/cart-flaky", "feat/billing-dashboard"}
	for i, name := range names {
		cr := want[name]
		cr.HeadRef, cr.HeadOwner, cr.BaseRef = name, "acme", "main"
		cr.URL = fmt.Sprintf("https://forge.test/acme/api/pull/%d", cr.Number)
		cr.UpdatedAt = time.Date(2026, 9, 20, 10, i, 0, 0, time.UTC).UnixMilli()
		forge.AddChangeRequest(cr)
	}
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh(), wireapp.WithTrackerGrace(time.Second))
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	gitOut(t, repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	for _, n := range names {
		gitOut(t, repo.Dir, "branch", n)
	}
	rec := app.ImportRepo(t, repo.Dir)
	task := createTask(t, app, "Glyph status", rec.ID)
	for _, n := range names {
		if _, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: n, TaskID: task.ID}); err != nil {
			t.Fatalf("AddExistingBranch %s: %v", n, err)
		}
	}
	byName := map[string]string{}
	for _, b := range branchesOf(t, app, task.ID) {
		byName[b.Name] = b.ID
	}

	var got map[string]adewire.ChangeRequest
	testx.WaitUntil(t, waitFor, func() bool {
		prs, err := app.W.AdeTask.ChangeRequests(ctx)
		if err != nil {
			return false
		}
		got = map[string]adewire.ChangeRequest{}
		for _, n := range names {
			if cr, ok := prs.Branches[byName[n]]; ok {
				got[n] = cr
			}
		}
		return len(got) == len(names)
	})
	for name, w := range want {
		g := got[name]
		wantState := w.State
		if g.State != wantState || g.ChecksState != w.ChecksState || g.ReviewDecision != w.ReviewDecision ||
			g.Mergeable != w.Mergeable || g.AutoMerge != w.AutoMerge ||
			!equalCount(g.Comments, w.Comments) || !equalCount(g.Reviews, w.Reviews) {
			t.Errorf("%s = %+v, want state %q checks %q review %q mergeable %q autoMerge %v comments %v reviews %v",
				name, g, wantState, w.ChecksState, w.ReviewDecision, w.Mergeable, w.AutoMerge, deref(w.Comments), deref(w.Reviews))
		}
	}
	app.Contract(t, "ade-pr-glyph", "AdeTaskService.ChangeRequests", adewire.ChangeRequestsResult{Branches: got}, tpMask)
}

// equalCount compares two optional totals; nil is unknown, not zero.
func equalCount(a, b *int) bool {
	if a == nil || b == nil {
		return a == b
	}
	return *a == *b
}

func deref(p *int) any {
	if p == nil {
		return nil
	}
	return *p
}
