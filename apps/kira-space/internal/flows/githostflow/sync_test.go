package githostflow_test

import (
	"encoding/json"
	"fmt"
	"slices"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// syncRig is a plain clone of the fake forge, no ADE task.
type syncRig struct {
	t      *testing.T
	app    *wireapp.App
	forge  *fakehost.Forge
	dir    string
	gs     *wirestream.GitStream
	gitID  string
	events int
}

func newSyncRig(t *testing.T, forge *fakehost.Forge, opts ...wireapp.Opt) *syncRig {
	t.Helper()
	app := wireapp.New(t, append(opts, wireapp.WithGitHost(forge), wireapp.WithoutGh())...)
	dir := app.Work + "/r"
	bare := app.NewBare("r-remote")
	seed := app.NewRepo("r-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	bare.Clone(dir)
	git(t, dir, "remote", "set-url", "origin", "https://forge.test/acme/r.git")
	git(t, dir, "branch", "feat/a")
	git(t, dir, "branch", "feat/b")
	r := &syncRig{t: t, app: app, forge: forge, dir: dir}
	r.open()
	return r
}

func (r *syncRig) open() {
	r.t.Helper()
	r.gs = r.app.OpenGitStream()
	var opened gitrpc.RepoOpenResult
	r.gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: r.dir}, &opened)
	if opened.Kind != "ok" || opened.Repo == nil {
		r.t.Fatalf("repo.open = %+v", opened)
	}
	r.gitID = opened.Repo.RepoID
	r.events = 0
}

func (r *syncRig) index() gitrpc.BranchChangeRequestIndexResult {
	r.t.Helper()
	return wirestream.GitCall[gitrpc.BranchChangeRequestIndexResult](r.t, r.gs, "branch.changeRequestIndex",
		gitrpc.BranchChangeRequestIndexParams{RepoID: r.gitID})
}

// sync runs one sync and waits for it to end.
func (r *syncRig) sync() {
	r.t.Helper()
	wirestream.GitCall[struct{}](r.t, r.gs, "branch.syncChangeRequests", gitrpc.BranchSyncChangeRequestsParams{RepoID: r.gitID, Wait: true})
}

// changedEvents counts changeRequestsChanged events pushed since the last open.
func (r *syncRig) changedEvents() int {
	n := 0
	for _, e := range r.gs.Events("repo.changed") {
		var p struct{ Kind string }
		if raw, ok := e.Data.(json.RawMessage); ok && json.Unmarshal(raw, &p) == nil && p.Kind == "changeRequestsChanged" {
			n++
		}
	}
	return n
}

func (r *syncRig) waitChanged(want int) {
	r.t.Helper()
	deadline := time.Now().Add(waitFor)
	for r.changedEvents() < want {
		if time.Now().After(deadline) {
			r.t.Fatalf("changeRequestsChanged events = %d, want %d", r.changedEvents(), want)
		}
		time.Sleep(10 * time.Millisecond)
	}
}

func (r *syncRig) byBranch() map[string][]gitrpc.ChangeRequestRecord {
	out := map[string][]gitrpc.ChangeRequestRecord{}
	for _, b := range r.index().Branches {
		out[b.Name] = []gitrpc.ChangeRequestRecord{b.ChangeRequest}
	}
	return out
}

// followChecks follows or focuses the repository's checks; it returns the awaited args.Numbers.
func (r *syncRig) followChecks(args testseam.FollowChecksArgs) []int {
	r.t.Helper()
	args.Dir = r.dir
	res, err := r.app.Test.FollowChecks(ctx, args)
	if err != nil {
		r.t.Fatalf("FollowChecks: %v", err)
	}
	return res.Awaited
}

func ms(d time.Duration) *int64 { return new(d.Milliseconds()) }

func cr(number int, state, head string, updated int64) githost.ChangeRequest {
	return githost.ChangeRequest{
		Number: number, Title: "PR " + head, State: state, HeadRef: head, HeadOwner: "acme", BaseRef: "main",
		HeadSha: "abc", UpdatedAt: updated, URL: "https://forge.test/acme/r/-/merge_requests/" + head,
	}
}

func seedForge() *fakehost.Forge {
	forge := fakehost.New()
	now := time.Now().UnixMilli()
	forge.AddChangeRequest(cr(1, "open", "feat/a", now-3000))
	forge.AddChangeRequest(cr(2, "merged", "feat/b", now-2000))
	forge.AddChangeRequest(cr(3, "draft", "feat/c", now-1000))
	return forge
}

// Cold load backfills once; a relaunch serves the index, asking only whether anything changed.
func TestChangeRequestIndexColdAndRestart(t *testing.T) {
	forge := seedForge()
	r := newSyncRig(t, forge)

	if ix := r.index(); ix.Complete || len(ix.Branches) != 0 {
		t.Fatalf("index before any sync = %+v, want empty", ix)
	}
	r.sync()
	ix := r.index()
	if !ix.Complete || ix.SyncedAt == 0 || len(ix.Branches) != 3 {
		t.Fatalf("index after backfill = %+v, want complete with 3 branches", ix)
	}
	by := r.byBranch()
	if by["feat/a"][0].State != "open" || by["feat/b"][0].State != "merged" || !by["feat/c"][0].Draft {
		t.Fatalf("index rows = %+v, want open, merged and a draft", by)
	}
	if n := forge.Count("Page:"); n != 1 {
		t.Fatalf("Page calls after backfill = %d, want 1", n)
	}

	r.app.Restart()
	before := len(forge.Calls())
	r.open()
	if ix := r.index(); !ix.Complete || len(ix.Branches) != 3 {
		t.Fatalf("index after restart = %+v, want the persisted 3 branches", ix)
	}
	if got := len(forge.Calls()); got != before {
		t.Fatalf("host calls before the first sync after restart = %v, want none", forge.Calls()[before:])
	}
	r.sync()
	for _, c := range forge.Calls()[before:] {
		if c != "Probe:304" && c[:7] != "Checks:" {
			t.Fatalf("host call after restart = %q, want only Probe:304 (and the first sweep's Checks)", c)
		}
	}
	if forge.Count("Probe:304") != 1 || forge.Count("Page:") != 1 {
		t.Fatalf("calls = %v, want one 304 probe and no new page", forge.Calls())
	}
}

// A delta fetches only changes: one page, one changeRequestsChanged event.
func TestChangeRequestIndexDelta(t *testing.T) {
	forge := seedForge()
	r := newSyncRig(t, forge)
	r.sync()
	r.waitChanged(1)

	now := time.Now().UnixMilli()
	forge.SetChangeRequest(cr(1, "merged", "feat/a", now))
	forge.AddChangeRequest(cr(4, "open", "feat/d", now))
	pages, probes := forge.Count("Page:"), forge.Count("Probe:200")
	r.sync()
	r.waitChanged(2)

	if forge.Count("Probe:200")-probes != 1 || forge.Count("Page:")-pages != 1 {
		t.Fatalf("calls = %v, want one 200 probe and one extra page", forge.Calls())
	}
	by := r.byBranch()
	if by["feat/a"][0].State != "merged" || by["feat/d"][0].Number != 4 || len(by) != 4 {
		t.Fatalf("index after delta = %+v, want feat/a merged and feat/d added", by)
	}
	if got := r.changedEvents(); got != 2 {
		t.Fatalf("changeRequestsChanged events = %d, want 2", got)
	}

	r.sync()
	if forge.Count("Page:")-pages != 1 || r.changedEvents() != 2 {
		t.Fatalf("an unchanged sync fetched a page or pushed an event: %v", forge.Calls())
	}
}

// CI results move without the listing changing; a dropped request leaves the index.
func TestChangeRequestIndexChecksAndDeletion(t *testing.T) {
	forge := fakehost.New()
	now := time.Now().UnixMilli()
	pending := cr(1, "open", "feat/a", now-2000)
	pending.ChecksState = "PENDING"
	forge.AddChangeRequest(pending)
	alsoPending := cr(2, "open", "feat/b", now-1000)
	alsoPending.ChecksState = "PENDING"
	forge.AddChangeRequest(alsoPending)
	r := newSyncRig(t, forge)
	r.sync()
	r.waitChanged(1)
	if got := r.byBranch()["feat/a"][0].ChecksState; got != "PENDING" {
		t.Fatalf("checks state = %q, want PENDING", got)
	}

	forge.SetChecksState(1, "SUCCESS")
	r.sync()
	r.waitChanged(2)
	if got := r.byBranch()["feat/a"][0].ChecksState; got != "SUCCESS" {
		t.Fatalf("checks state after refresh = %q, want SUCCESS", got)
	}
	if forge.Count("Probe:304") == 0 {
		t.Fatalf("calls = %v, want the listing probed unchanged while checks moved", forge.Calls())
	}

	forge.RemoveChangeRequest(2)
	r.sync()
	if _, ok := r.byBranch()["feat/b"]; ok {
		t.Fatalf("index still holds the deleted change request: %+v", r.byBranch())
	}
}

// While an agent waits on checks, pending ones are read on the checks interval, drafts included,
// whatever the window's focus; a rate limited host is still left alone.
func TestChangeRequestIndexWatchedChecks(t *testing.T) {
	forge := fakehost.New()
	now := time.Now().UnixMilli()
	for i, state := range []string{"open", "draft"} {
		pending := cr(i+1, state, fmt.Sprintf("feat/%c", 'a'+i), now-int64(2000-i))
		pending.ChecksState = "PENDING"
		forge.AddChangeRequest(pending)
	}
	r := newSyncRig(t, forge, wireapp.WithChangeRequestSync(testopts.CRSync{
		Enabled: true, StartDelayMs: ms(time.Hour), MinGapMs: ms(time.Millisecond), ChecksIntervalMs: ms(100 * time.Millisecond),
		FocusedIntervalMs: ms(time.Hour), BlurredIntervalMs: ms(time.Hour), SweepIntervalMs: ms(time.Hour),
	}))
	r.sync()
	focus := func(on bool) { r.followChecks(testseam.FollowChecksArgs{Focus: &on}) }
	focus(false)
	quiet := func(why string) {
		t.Helper()
		before := len(forge.Calls())
		time.Sleep(350 * time.Millisecond)
		if got := forge.Calls()[before:]; len(got) != 0 {
			t.Fatalf("%s: host calls = %v, want none", why, got)
		}
	}
	quiet("blurred and unwatched")

	reads := func(want int) {
		t.Helper()
		seen := forge.Count("Checks:2")
		testx.WaitUntil(t, waitFor, func() bool { return forge.Count("Checks:2") >= seen+want })
	}
	r.followChecks(testseam.FollowChecksArgs{Follow: new(true)})
	reads(2)
	focus(true)
	focus(false)
	reads(2)

	forge.SetRateLimited(time.Now().Add(time.Hour))
	testx.WaitUntil(t, waitFor, func() bool {
		before := len(forge.Calls())
		time.Sleep(250 * time.Millisecond)
		return len(forge.Calls()) == before
	})
	quiet("rate limited")
}

// A new head with no checks yet counts as pending until the host reports them.
func TestChangeRequestIndexAwaitsChecksOfNewHead(t *testing.T) {
	forge := fakehost.New()
	pushed := cr(1, "open", "feat/a", time.Now().UnixMilli()-2000)
	pushed.ChecksState = "SUCCESS"
	forge.AddChangeRequest(pushed)
	r := newSyncRig(t, forge, wireapp.WithChangeRequestSync(testopts.CRSync{
		Enabled: true, StartDelayMs: ms(time.Hour), MinGapMs: ms(time.Millisecond), ChecksIntervalMs: ms(100 * time.Millisecond),
		FocusedIntervalMs: ms(time.Hour), BlurredIntervalMs: ms(time.Hour), SweepIntervalMs: ms(time.Hour),
	}))
	r.sync()
	awaited := func() bool { return slices.Contains(r.followChecks(testseam.FollowChecksArgs{Numbers: []int{1}}), 1) }
	if awaited() {
		t.Fatal("the first ingest awaits checks, want none")
	}

	pushed.HeadSha, pushed.ChecksState, pushed.UpdatedAt = "def", "", time.Now().UnixMilli()
	forge.SetChangeRequest(pushed)
	r.sync()
	if !awaited() {
		t.Fatal("a new head with no checks is not awaited")
	}
	r.followChecks(testseam.FollowChecksArgs{Follow: new(true)})
	forge.SetChecksState(1, "FAILURE")
	testx.WaitUntil(t, waitFor, func() bool {
		return !awaited() && r.byBranch()["feat/a"][0].ChecksState == "FAILURE"
	})
}

// A different signed-in account drops and rebuilds the index.
func TestChangeRequestIndexAccountChange(t *testing.T) {
	forge := seedForge()
	r := newSyncRig(t, forge)
	r.sync()
	forge.SetAccount("someone-else")
	forge.RemoveChangeRequest(2)
	pages := forge.Count("Page:")
	r.sync()
	if forge.Count("Page:") != pages+1 {
		t.Fatalf("calls = %v, want a full backfill after the account change", forge.Calls())
	}
	if by := r.byBranch(); len(by) != 2 || by["feat/b"] != nil {
		t.Fatalf("index after account change = %+v, want the 2 remaining branches", by)
	}
}

// A rate limited host is not called before its reset.
func TestChangeRequestIndexRateLimit(t *testing.T) {
	forge := seedForge()
	r := newSyncRig(t, forge)
	r.sync()

	forge.SetChangeRequest(cr(1, "closed", "feat/a", time.Now().UnixMilli()))
	forge.SetRateLimited(time.Now().Add(time.Hour))
	r.sync()
	limited := len(forge.Calls())
	r.sync()
	r.sync()
	if got := len(forge.Calls()); got != limited {
		t.Fatalf("host calls while rate limited: %v, want none after the first rejection", forge.Calls()[limited:])
	}
	if ix := r.index(); !ix.Complete || ix.Branches == nil || r.byBranch()["feat/a"][0].State != "open" {
		t.Fatalf("index while rate limited = %+v, want the cached rows", ix)
	}
}

// A merged request with no branch has no tip: left out.
func TestChangeRequestIndexSkipsDeletedMergedBranch(t *testing.T) {
	forge := seedForge()
	forge.AddChangeRequest(cr(9, "merged", "gone", time.Now().UnixMilli()-4000))
	r := newSyncRig(t, forge)
	r.sync()
	by := r.byBranch()
	if _, ok := by["gone"]; ok || len(by) != 3 {
		t.Fatalf("index = %+v, want the 3 live branches only", by)
	}
}

// A delta overflowing the page cap resumes as a walk to the old watermark.
func TestChangeRequestIndexDeltaOverflowStopsAtFloor(t *testing.T) {
	forge := fakehost.New()
	now := time.Now().UnixMilli()
	for i := range 150 {
		forge.AddChangeRequest(cr(i+1, "open", fmt.Sprintf("old/%d", i), now-48*int64(time.Hour/time.Millisecond)-int64(i)*60_000))
	}
	r := newSyncRig(t, forge, wireapp.WithChangeRequestSync(testopts.CRSync{
		MinGapMs: ms(time.Millisecond), ChecksIntervalMs: ms(time.Millisecond), PageCap: new(1),
		BackoffInitialMs: ms(20 * time.Millisecond), BackoffMaxMs: ms(100 * time.Millisecond),
	}))
	r.sync()
	r.sync()
	if !r.index().Complete {
		t.Fatal("backfill incomplete after two single-page runs of 150 requests")
	}
	for i := range 250 {
		forge.AddChangeRequest(cr(1000+i, "open", fmt.Sprintf("new/%d", i), now+int64(i)*1000))
	}
	pages := forge.Count("Page:")
	r.sync()
	if r.index().Complete {
		t.Fatal("index complete after a delta that overflowed the page cap")
	}
	r.sync()
	r.sync()
	if !r.index().Complete {
		t.Fatal("resumed walk did not complete at the floor")
	}
	if got := forge.Count("Page:") - pages; got != 3 {
		t.Fatalf("pages read = %d, want 3 (delta 1, resumed walk 2): the walk must stop at the floor", got)
	}
}

func TestChangeRequestIndexTimerContinuesWalk(t *testing.T) {
	forge := fakehost.New()
	now := time.Now().UnixMilli()
	for i := range 250 {
		forge.AddChangeRequest(cr(i+1, "open", fmt.Sprintf("p/%d", i), now-int64(i)*1000))
	}
	r := newSyncRig(t, forge, wireapp.WithChangeRequestSync(testopts.CRSync{
		Enabled: true, StartDelayMs: ms(time.Millisecond), MinGapMs: ms(300 * time.Millisecond), ContinueDelayMs: ms(time.Millisecond),
		PageCap: new(1), FocusedIntervalMs: ms(time.Hour), ChecksIntervalMs: ms(time.Hour),
		BackoffInitialMs: ms(20 * time.Millisecond), BackoffMaxMs: ms(100 * time.Millisecond),
	}))
	deadline := time.Now().Add(5 * time.Second)
	for !r.index().Complete {
		if time.Now().After(deadline) {
			t.Fatal("walk did not complete from timer-driven continuations")
		}
		time.Sleep(50 * time.Millisecond)
	}
}
