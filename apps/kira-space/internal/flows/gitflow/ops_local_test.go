package gitflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

func contains(list []string, s string) bool {
	for _, x := range list {
		if x == s {
			return true
		}
	}
	return false
}

func TestCheckoutDirtyAutostash(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("base", map[string]string{"f.txt": "base\n"})
	repo.Branch("feature", "")
	repo.Checkout("feature")
	repo.Commit("feature change", map[string]string{"f.txt": "feature\n"})
	repo.Checkout("main")
	repo.Write("f.txt", "local\n")
	id := r.open(repo.Dir).RepoID

	pf := call[gitpreflight.CheckoutPreflight](t, r.gs, "preflight.checkout", gitrpc.PreflightCheckoutParams{RepoID: id, Target: "feature", Mode: "switch"})
	r.app.Contract(t, "git-stash", "git:preflight.checkout#dirty", pf)
	if pf.Verdict != "blocked" || !contains(pf.Routes, "autoStash") {
		t.Fatalf("preflight = verdict %q routes %v, want blocked with the autoStash route", pf.Verdict, pf.Routes)
	}
	on := true
	if snap := r.setSettings(id, gitrpc.RepoSettingsPatchWire{CheckoutAutoStash: &on}); !snap.CheckoutAutoStash {
		t.Fatalf("settings after set = %+v", snap)
	}

	res := r.mustOp(id, gitsession.OpRequest{Kind: "checkout", Target: "feature", Mode: "switch", AutoStash: true})
	if res.Head.Kind != "branch" || res.Head.Name != "feature" {
		t.Fatalf("head after checkout = %+v, want feature", res.Head)
	}
	if got := repo.Git("rev-parse", "--abbrev-ref", "HEAD"); got != "feature" {
		t.Fatalf("git HEAD = %q, want feature", got)
	}
	if out := repo.Git("status", "--porcelain"); out != "" {
		t.Fatalf("tree not clean after autostash checkout: %q", out)
	}
	if got, _ := os.ReadFile(filepath.Join(repo.Dir, "f.txt")); string(got) != "feature\n" {
		t.Fatalf("f.txt = %q, want the feature version", got)
	}
	stashes := call[gitrpc.StashListResult](t, r.gs, "stash.list", gitrpc.StashListParams{RepoID: id})
	r.app.Contract(t, "git-stash", "git:stash.list#autostash", stashes, flowharness.Mask("sha", "baseSha", "indexSha", "timestamp"))
	if len(stashes.Entries) != 1 || stashes.Entries[0].Branch == nil || *stashes.Entries[0].Branch != "main" {
		t.Fatalf("stash.list = %+v, want one entry tagged with main", stashes.Entries)
	}
	if show := repo.Git("show", stashes.Entries[0].Sha+":f.txt"); show != "local" {
		t.Fatalf("stashed f.txt = %q, want the local edit", show)
	}

	recent, err := r.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 20})
	if err != nil {
		t.Fatal(err)
	}
	var found *oplog.Record
	for i := range recent {
		if recent[i].RepoName == "proj" && recent[i].Status == oplog.StatusOK {
			found = &recent[i]
			break
		}
	}
	if found == nil {
		t.Fatalf("ops log has no ok row for proj: %+v", recent)
	}
}

func TestStashFlows(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("base", map[string]string{"a.txt": "a\n", "b.txt": "b\n"})
	id := r.open(repo.Dir).RepoID

	repo.Write("a.txt", "a edited\n")
	r.mustOp(id, gitsession.OpRequest{Kind: "stashPush", Message: ptr("first")})
	repo.Write("b.txt", "b edited\n")
	repo.Write("u.txt", "untracked\n")
	r.mustOp(id, gitsession.OpRequest{Kind: "stashPush", Message: ptr("second"), IncludeUntracked: true})

	list := call[gitrpc.StashListResult](t, r.gs, "stash.list", gitrpc.StashListParams{RepoID: id})
	if len(list.Entries) != 2 || !strings.Contains(list.Entries[0].Message, "second") || !list.Entries[0].IncludedUntracked {
		t.Fatalf("stash.list = %+v, want second (with untracked) over first", list.Entries)
	}
	if list.Entries[0].Sha != repo.Git("rev-parse", "stash@{0}") {
		t.Fatalf("top stash sha %s is not stash@{0}", list.Entries[0].Sha)
	}
	show := call[gitsession.StashShowResult](t, r.gs, "stash.show", gitrpc.StashShowParams{RepoID: id, SHA: list.Entries[0].Sha})
	kinds := map[string]porcelain.FileChangeKind{}
	for _, c := range show.Changes {
		kinds[c.Path] = c.Kind
	}
	if kinds["b.txt"] != porcelain.FileModified || kinds["u.txt"] != porcelain.FileAdded {
		t.Fatalf("stash.show changes = %v, want b.txt modified and u.txt added", kinds)
	}

	// A commit that touches the stashed file turns the pop into a conflict.
	r.external(func() { repo.Commit("diverge b", map[string]string{"b.txt": "b committed\n"}) })
	top := list.Entries[0]
	pf := call[gitpreflight.StashPopPreflight](t, r.gs, "preflight.stashPop", gitrpc.PreflightStashPopParams{RepoID: id, SHA: top.Sha, Index: top.Index})
	if pf.Verdict != "willConflict" {
		t.Fatalf("preflight.stashPop = %q, want willConflict", pf.Verdict)
	}
	res := r.op(id, gitsession.OpRequest{Kind: "stashPop", Sha: top.Sha, Index: top.Index})
	if res.OK || res.Error == nil || res.Error.Kind != "StashConflict" {
		t.Fatalf("conflicting pop = %+v err %+v, want a StashConflict error", res, res.Error)
	}
	if st := r.status(id); st.Counts.Unmerged == 0 {
		t.Fatalf("no unmerged paths after the conflicting pop: %+v", st.Counts)
	}
	after := call[gitrpc.StashListResult](t, r.gs, "stash.list", gitrpc.StashListParams{RepoID: id})
	if len(after.Entries) != 2 {
		t.Fatalf("stash list after conflicting pop = %d entries, want 2 (stash kept)", len(after.Entries))
	}
	repo.Git("reset", "--hard", "-q")
	repo.Git("clean", "-fdq")

	bpf := call[gitpreflight.StashBranchPreflight](t, r.gs, "preflight.stashBranch", gitrpc.PreflightStashBranchParams{RepoID: id, SHA: top.Sha, Branch: "from-stash"})
	if bpf.Verdict != "clean" {
		t.Fatalf("preflight.stashBranch = %+v, want clean", bpf)
	}
	r.mustOp(id, gitsession.OpRequest{Kind: "stashBranch", Sha: top.Sha, Index: top.Index, Branch: "from-stash"})
	if got := repo.Git("rev-parse", "--abbrev-ref", "HEAD"); got != "from-stash" {
		t.Fatalf("HEAD = %q after stash branch", got)
	}
	if got, _ := os.ReadFile(filepath.Join(repo.Dir, "u.txt")); string(got) != "untracked\n" {
		t.Fatalf("u.txt after stash branch = %q", got)
	}

	t.Run("global bucket is shared by linked worktrees", func(t *testing.T) {
		repo.Git("reset", "--hard", "-q")
		repo.Git("clean", "-fdq")
		repo.Checkout("main")
		repo.Write("a.txt", "parked\n")
		linked := repo.LinkedWorktree("linked")
		lid := r.open(linked.Dir).RepoID
		r.mustOp(id, gitsession.OpRequest{Kind: "globalStashSave", Label: "parked work"})
		for name, rid := range map[string]string{"main": id, "linked": lid} {
			g := call[gitrpc.StashListResult](t, r.gs, "globalStash.list", gitrpc.GlobalStashListParams{RepoID: rid})
			if len(g.Entries) != 1 || !strings.Contains(g.Entries[0].Message, "parked work") || g.Entries[0].Scope != porcelain.StashScopeGlobal {
				t.Fatalf("globalStash.list for %s = %+v, want the parked entry", name, g.Entries)
			}
		}
	})
}

func ptr[T any](v T) *T { return &v }

func TestWorktreeAddRemove(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("base", map[string]string{"a.txt": "a\n"})
	repo.Branch("wt-branch", "")
	id := r.open(repo.Dir).RepoID
	path := filepath.Join(r.app.Work, "wt1")

	add := gitrpc.PreflightWorktreeAddParams{RepoID: id, Path: path, Mode: "existingBranch", Branch: "wt-branch"}
	pf := call[gitpreflight.WorktreeAddPreflight](t, r.gs, "preflight.worktreeAdd", add)
	if pf.Verdict != "clean" {
		t.Fatalf("preflight.worktreeAdd = %+v, want clean", pf)
	}
	r.mustOp(id, gitsession.OpRequest{Kind: "worktreeAdd", Path: path, Mode: "existingBranch", Branch: "wt-branch"})
	if !strings.Contains(repo.Git("worktree", "list", "--porcelain"), "worktree "+path) {
		t.Fatalf("git worktree list lacks %s", path)
	}
	list := call[gitrpc.WorktreeListResult](t, r.gs, "worktree.list", gitrpc.WorktreeListParams{RepoID: id})
	r.app.Contract(t, "git-worktree", "git:worktree.list#after-add", list, flowharness.Mask("head"), flowharness.Replace(r.app.Work, "<work>"))
	var listed *gitsession.WorktreeEntry
	for i, w := range list.Worktrees {
		if w.Path == path {
			listed = &list.Worktrees[i]
		}
	}
	if listed == nil || listed.Branch == nil || !strings.HasSuffix(*listed.Branch, "wt-branch") || len(list.Worktrees) != 2 {
		t.Fatalf("worktree.list = %+v, want main plus wt1 on wt-branch", list.Worktrees)
	}
	if again := call[gitpreflight.WorktreeAddPreflight](t, r.gs, "preflight.worktreeAdd", add); again.Verdict != "blocked" {
		t.Fatalf("second add to the same path = %q, want blocked", again.Verdict)
	}

	if err := os.WriteFile(filepath.Join(path, "dirty.txt"), []byte("x\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	rm := gitrpc.PreflightWorktreeRemoveParams{RepoID: id, Path: path}
	if dirty := call[gitpreflight.WorktreeRemovePreflight](t, r.gs, "preflight.worktreeRemove", rm); dirty.Verdict != "dirty" {
		t.Fatalf("remove preflight on a dirty worktree = %+v, want dirty", dirty)
	}
	if res := r.op(id, gitsession.OpRequest{Kind: "worktreeRemove", Path: path}); res.OK {
		t.Fatal("removing a dirty worktree without force succeeded")
	}
	if _, err := os.Stat(path); err != nil {
		t.Fatalf("dirty worktree vanished: %v", err)
	}
	if err := os.Remove(filepath.Join(path, "dirty.txt")); err != nil {
		t.Fatal(err)
	}
	if clean := call[gitpreflight.WorktreeRemovePreflight](t, r.gs, "preflight.worktreeRemove", rm); clean.Verdict != "clean" {
		t.Fatalf("remove preflight on a clean worktree = %+v, want clean", clean)
	}
	r.mustOp(id, gitsession.OpRequest{Kind: "worktreeRemove", Path: path})
	if _, err := os.Stat(path); !os.IsNotExist(err) {
		t.Fatalf("worktree directory still there: %v", err)
	}
	if strings.Contains(repo.Git("worktree", "list", "--porcelain"), path) {
		t.Fatal("git still lists the removed worktree")
	}
}

// Contract git-view-head: tests/ui/repo-commit-meta.spec.ts shows the operation in the view head.
func TestStatusInProgressCherryPick(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("base", map[string]string{"c.txt": "base\n"})
	repo.Branch("feat", "")
	repo.Checkout("feat")
	picked := repo.Commit("feat edits c", map[string]string{"c.txt": "feat\n"})
	repo.Checkout("main")
	repo.Commit("main edits c", map[string]string{"c.txt": "main\n"})
	if _, err := repo.GitErr("cherry-pick", picked); err == nil {
		t.Fatal("cherry-pick of a conflicting commit succeeded")
	}
	id := r.open(repo.Dir).RepoID
	st := r.status(id)
	if st.InProgress == nil || st.InProgress.Kind != gitpreflight.InProgressCherryPick {
		t.Fatalf("status.get = %+v, want a cherry-pick in progress", st.InProgress)
	}
	r.app.Contract(t, "git-view-head", "git:status.get#cherry-pick", st, flowharness.Mask("otherSha"))
}

func TestResetAndUndo(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	c1 := repo.Commit("one", map[string]string{"f.txt": "1\n"})
	repo.Commit("two", map[string]string{"f.txt": "2\n"})
	c3 := repo.Commit("three", map[string]string{"f.txt": "3\n"})
	repo.Write("f.txt", "dirty\n")
	id := r.open(repo.Dir).RepoID

	for _, mode := range []string{"soft", "mixed", "hard"} {
		pf := call[gitpreflight.ResetPreflight](t, r.gs, "preflight.reset", gitrpc.PreflightResetParams{RepoID: id, Target: c1, Mode: mode})
		if pf.Leaving != 2 || pf.Mode != mode {
			t.Fatalf("preflight.reset %s = %+v, want leaving 2", mode, pf)
		}
		if (mode == "hard") != (len(pf.Destroys) > 0) || (mode == "hard") != pf.RequiresTypedConfirmation {
			t.Fatalf("preflight.reset %s destroys %v typed %v", mode, pf.Destroys, pf.RequiresTypedConfirmation)
		}
	}

	if res := r.op(id, gitsession.OpRequest{Kind: "reset", Target: c1, Mode: "hard"}); res.OK || res.Error == nil || res.Error.Kind != "ConfirmationRequired" {
		t.Fatalf("hard reset without the typed token = %+v, want ConfirmationRequired", res)
	}
	if repo.Git("rev-parse", "HEAD") != c3 {
		t.Fatal("refused hard reset moved HEAD")
	}

	mixed := r.mustOp(id, gitsession.OpRequest{Kind: "reset", Target: c1, Mode: "mixed"})
	if mixed.Undo == nil || repo.Git("rev-parse", "HEAD") != c1 {
		t.Fatalf("mixed reset = %+v, HEAD %s", mixed, repo.Git("rev-parse", "HEAD"))
	}
	if got, _ := os.ReadFile(filepath.Join(repo.Dir, "f.txt")); string(got) != "dirty\n" {
		t.Fatalf("mixed reset touched the working tree: %q", got)
	}
	peek := call[gitrpc.UndoPeekResult](t, r.gs, "undo.peek", gitrpc.UndoPeekParams{RepoID: id})
	if peek.Slot == nil || !strings.HasPrefix(peek.Slot.Label, "Reset (mixed)") || peek.Slot.RecoverySha != c3 {
		t.Fatalf("undo.peek = %+v, want the mixed reset recovering %s", peek.Slot, c3)
	}
	undone := call[gitsession.OpResult](t, r.gs, "undo.run", gitrpc.UndoRunParams{RepoID: id, ID: peek.Slot.ID})
	if !undone.OK || repo.Git("rev-parse", "HEAD") != c3 || undone.Head.Name != "main" {
		t.Fatalf("undo = %+v, HEAD %s, want main back at %s", undone, repo.Git("rev-parse", "HEAD"), c3)
	}
	if got := repo.Git("rev-parse", "--abbrev-ref", "HEAD"); got != "main" {
		t.Fatalf("branch after undo = %q", got)
	}

	token := c1[:7]
	hard := r.mustOp(id, gitsession.OpRequest{Kind: "reset", Target: c1, Mode: "hard", ConfirmToken: &token})
	if repo.Git("rev-parse", "HEAD") != c1 || repo.Git("status", "--porcelain") != "" || hard.Undo == nil {
		t.Fatalf("hard reset left HEAD %s status %q", repo.Git("rev-parse", "HEAD"), repo.Git("status", "--porcelain"))
	}
	back := call[gitsession.OpResult](t, r.gs, "undo.run", gitrpc.UndoRunParams{RepoID: id, ID: hard.Undo.ID})
	if !back.OK || repo.Git("rev-parse", "HEAD") != c3 {
		t.Fatalf("undo of the hard reset = %+v", back)
	}
}
