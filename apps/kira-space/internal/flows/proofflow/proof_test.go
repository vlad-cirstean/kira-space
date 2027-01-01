package proofflow

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/proof"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

var maskIDs = flowtest.Mask("id", "closedAt", "createdAt", "linkedAt", "version")

func TestProofCloseAndRead(t *testing.T) {
	f := newFixture(t)
	c := f.save(t, "Checkout fix", tableStep("Orders before"), documentStep("Doc hit"), keyValueStep("Stats"))
	if c.Name != "Checkout fix" || c.Slug != "checkout-fix" {
		t.Fatalf("saved = %+v", c)
	}

	list := f.proofs(t)
	if len(list) != 1 || len(list[0].Steps) != 3 {
		t.Fatalf("proofs = %+v", list)
	}
	f.app.Contract(t, "proof", "AdeTaskService.TaskProofs", list, maskIDs)

	det := session(t, f.app, list[0].ProofID)
	if len(det.Current.Steps) != 3 {
		t.Fatalf("detail = %+v", det)
	}
	for i, s := range det.Current.Steps {
		if s.Ordinal != i+1 {
			t.Fatalf("step %d = %+v", i, s)
		}
	}
	f.app.Contract(t, "proof", "ProofService.Session", det, maskIDs)

	for i, key := range []string{"table", "document", "keyvalue"} {
		st, err := f.app.W.Proof.Step(bridge.ProofStepArgs{SessionID: list[0].ProofID, Rev: det.Current.Rev, Ordinal: i + 1})
		if err != nil {
			t.Fatal(err)
		}
		f.app.Contract(t, "proof", "ProofService.Step#"+key, st, maskIDs)
	}

	// Large integers survive as written.
	st, _ := f.app.W.Proof.Step(bridge.ProofStepArgs{SessionID: list[0].ProofID, Rev: det.Current.Rev, Ordinal: 1})
	if !bytes.Contains(st.Data, []byte("9007199254740993")) {
		t.Fatalf("integer precision lost: %s", st.Data)
	}
	// The proof window's cell editor shows this cell (tests/ui/proof-window.spec.ts).
	if !bytes.Contains(st.Data, []byte(`"alpha"`)) {
		t.Fatalf("first-row name missing: %s", st.Data)
	}
}

func TestProofNameCollision(t *testing.T) {
	f := newFixture(t)
	f.save(t, "Same Name", keyValueStep("one"))
	delete(f.last, "Same Name")
	f.slug = "other-folder"
	msg := f.saveFail(t, "same NAME", keyValueStep("two"))
	if !strings.Contains(msg, "proofs/same-name/") || !strings.Contains(msg, "Pick another name") {
		t.Fatalf("message = %q, want a name-taken error", msg)
	}
}

func TestProofEditFlow(t *testing.T) {
	f := newFixture(t)
	f.save(t, "Edit me", keyValueStep("keep"), keyValueStep("replace"), keyValueStep("drop"))
	id := f.idOf(t, "Edit me")
	cur := session(t, f.app, id)

	if err := f.app.W.Proof.SetViewState(bridge.ProofSetViewStateArgs{SessionID: id, Rev: cur.Current.Rev, Ordinal: 1, State: proof.ViewState{}}); err != nil {
		t.Fatal(err)
	}

	f.newest(t)
	if _, err := f.app.W.Proof.OpenWindow(bridge.ProofOpenArgs{TaskID: f.taskID, Slug: "newest"}); err != nil {
		t.Fatal(err)
	}
	// Another agent's edit of an older proof lands as the next revision, no approval queued.
	r := keyValueStep("replaced")
	r["replacesOrdinal"] = 2
	c := f.edit(t, "Edit me", map[string]any{"keepOrdinal": 1}, r, keyValueStep("brand new"))
	if strings.Contains(c.Reply, "pending") || !strings.Contains(c.Reply, "accepted") {
		t.Fatalf("edit reply = %q, want accepted", c.Reply)
	}
	if all, err := f.app.W.ApprovalsSvc.List(); err != nil || len(all) != 0 {
		t.Fatalf("approvals = %+v, %v; want none", all, err)
	}

	det := session(t, f.app, id)
	if det.Current.Rev != cur.Current.Rev+1 || len(det.Current.Steps) != 3 {
		t.Fatalf("after edit = %+v, want the next revision with three steps", det)
	}
	var diffs []string
	for _, s := range det.Current.Steps {
		diffs = append(diffs, s.Diff)
	}
	if strings.Join(diffs, ",") != "unchanged,changed,added" {
		t.Fatalf("diffs = %v", diffs)
	}
	vs, err := f.app.W.Proof.ViewState(bridge.ProofRevArgs{SessionID: id, Rev: det.Current.Rev})
	if err != nil || len(vs) != 1 || vs[0].Ordinal != 1 {
		t.Fatalf("view state after the edit = %+v, %v; want the unchanged step's", vs, err)
	}
}

func TestProofDelete(t *testing.T) {
	f := newFixture(t)
	f.save(t, "Delete me", keyValueStep("x"))
	id := f.idOf(t, "Delete me")
	if err := f.app.W.Proof.Delete(bridge.ProofSessionArgs{SessionID: id}); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(f.folder, "proofs", "delete-me", "proof.md")); !os.IsNotExist(err) {
		t.Fatalf("folder after delete: %v, want gone", err)
	}
	if list := f.proofs(t); len(list) != 0 {
		t.Fatalf("proofs after delete = %+v", list)
	}
	f.save(t, "Delete me", keyValueStep("again"))
}

func TestProofWindow(t *testing.T) {
	f := newFixture(t)
	f.save(t, "Window", keyValueStep("x"))
	id := f.idOf(t, "Window")

	res, err := f.app.W.Proof.OpenWindow(bridge.ProofOpenArgs{TaskID: f.taskID, Slug: "window"})
	if err != nil || !res.Opened || !strings.HasPrefix(res.Key, proof.WindowKeyPrefix) {
		t.Fatalf("OpenWindow = %+v, %v", res, err)
	}
	f.app.Contract(t, "proof-window", "ProofService.OpenWindow", res, maskIDs)
	tg, err := f.app.W.Proof.WindowTarget(bridge.ProofWindowKeyArgs{Key: res.Key})
	if err != nil || tg.SessionID == nil || *tg.SessionID != id {
		t.Fatalf("WindowTarget = %+v, %v", tg, err)
	}
	again, err := f.app.W.Proof.OpenWindow(bridge.ProofOpenArgs{TaskID: f.taskID, Slug: "window"})
	if err != nil || again.Opened || again.Key != res.Key {
		t.Fatalf("second OpenWindow = %+v, %v; want the same window raised", again, err)
	}
}
