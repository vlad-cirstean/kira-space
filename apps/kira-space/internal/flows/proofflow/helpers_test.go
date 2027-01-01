package proofflow

import (
	"context"
	"encoding/json"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

var ctx = context.Background()

// fixture is an app with one task whose folder holds the proofs.
type fixture struct {
	app    *wireapp.App
	taskID string
	folder string
	// last holds each proof's written steps, so edits address them by ordinal.
	last map[string][]map[string]any
	// summary goes to the next proof; slug names the next write's folder once.
	summary, slug string
}

func newFixture(t *testing.T, opts ...wireapp.Opt) *fixture {
	t.Helper()
	app := wireapp.New(t, opts...)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Login form"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	dir, err := app.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	return &fixture{app: app, taskID: task.ID, folder: dir.Path, last: map[string][]map[string]any{}}
}

type saved struct {
	ID, Slug, Name string
	// Reply is the whole submit reply.
	Reply string
}

// slugs is the folder the app suggests for each proof name used here.
var slugs = map[string]string{
	"Bad image": "bad-image", "Bad markdown": "bad-markdown", "Checkout fix": "checkout-fix",
	"Delete me": "delete-me", "Edit me": "edit-me", "Error report": "error-report", "Explained": "explained",
	"Login page": "login-page", "Login": "login", "Newest": "newest", "Old view": "old-view",
	"Same Name": "same-name", "same NAME": "same-name", "Window": "window",
}

func slugOf(t *testing.T, name string) string {
	t.Helper()
	slug, ok := slugs[name]
	if !ok {
		t.Fatalf("no slug listed for proof %q", name)
	}
	return slug
}

// write renders proof.md and a side file per image or data file.
func (f *fixture) write(t *testing.T, name string, steps []map[string]any) string {
	t.Helper()
	slug := slugOf(t, name)
	if f.slug != "" {
		slug, f.slug = f.slug, ""
	}
	dir := filepath.Join(f.folder, "proofs", slug)
	if err := os.RemoveAll(dir); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	prev := f.last[name]
	var out []any
	var written []map[string]any
	fresh := 0
	for i, st := range steps {
		if k, ok := st["keepOrdinal"].(int); ok && k >= 1 && k <= len(prev) {
			st = prev[k-1]
		} else if r, ok := st["replacesOrdinal"].(int); ok && r >= 1 && r <= len(prev) {
			cp := map[string]any{}
			for key, v := range st {
				if key != "replacesOrdinal" {
					cp[key] = v
				}
			}
			cp["id"] = prev[r-1]["id"]
			st = cp
		}
		id, _ := st["id"].(string)
		if id == "" {
			id = fmt.Sprintf("s%d", i+1)
			if len(prev) > 0 {
				fresh++
				id = fmt.Sprintf("n%d", fresh)
			}
		}
		step := map[string]any{"id": id}
		keep := map[string]any{"id": id}
		for k, v := range st {
			keep[k] = v
			switch k {
			case "id", "image", "file", "data", "keepOrdinal", "replacesOrdinal":
			default:
				step[k] = v
			}
		}
		switch {
		case st["image"] != nil:
			raw := st["image"].([]byte)
			ext, _ := st["ext"].(string)
			if ext == "" {
				ext = "png"
			}
			file := id + "." + ext
			if err := os.WriteFile(filepath.Join(dir, file), raw, 0o644); err != nil {
				t.Fatal(err)
			}
			step["data"] = file
		case st["file"] != nil:
			file := st["file"].(string)
			raw, err := json.Marshal(st["data"])
			if err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(filepath.Join(dir, file), raw, 0o644); err != nil {
				t.Fatal(err)
			}
			step["data"] = file
		case st["view"] == "markdown":
			if d, ok := st["data"].(map[string]any); ok {
				step["inline"] = d["text"]
			}
		default:
			step["inline"] = st["data"]
		}
		delete(step, "ext")
		out = append(out, step)
		written = append(written, keep)
	}
	f.last[name] = written
	body, err := yaml.Marshal(map[string]any{"name": name, "summary": f.summary, "steps": out})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "proof.md"), append(append([]byte("---\n"), body...), []byte("---\n")...), 0o644); err != nil {
		t.Fatal(err)
	}
	return slug
}

// submit saves every task proof as agent session-1 and returns the reply.
func (f *fixture) submit(t *testing.T) string { return f.submitAs(t, "session-1") }

func (f *fixture) submitAs(t *testing.T, session string) string {
	t.Helper()
	var rels []string
	_ = filepath.WalkDir(f.folder, func(p string, d fs.DirEntry, err error) error {
		if rel, rerr := filepath.Rel(f.folder, p); err == nil && rerr == nil && !d.IsDir() && strings.HasPrefix(filepath.ToSlash(rel), "proofs/") {
			rels = append(rels, filepath.ToSlash(rel))
		}
		return nil
	})
	return f.syncFiles(t, session, rels)
}

// syncFiles is the task file sync an agent's write triggers.
func (f *fixture) syncFiles(t *testing.T, session string, rels []string) string {
	t.Helper()
	res, err := f.app.Test.SyncTaskFiles(ctx, testseam.SyncTaskFilesArgs{TaskID: f.taskID, SessionID: session, Paths: rels})
	if err != nil {
		t.Fatal(err)
	}
	return res.Reply
}

// save writes a proof and submits it; the proof must be accepted.
func (f *fixture) save(t *testing.T, name string, steps ...map[string]any) saved {
	t.Helper()
	slug := f.write(t, name, steps)
	reply := f.submit(t)
	if !strings.Contains(reply, "accepted") || strings.Contains(reply, "invalid 1") {
		t.Fatalf("submit of %q = %q, want accepted", name, reply)
	}
	return saved{ID: f.idOf(t, name), Slug: slug, Name: name, Reply: reply}
}

// saveFail writes a proof that must be refused and returns the reply.
func (f *fixture) saveFail(t *testing.T, name string, steps ...map[string]any) string {
	t.Helper()
	slug := f.write(t, name, steps)
	reply := f.submit(t)
	if !strings.Contains(reply, "invalid") || strings.Contains(reply, "invalid 0") {
		t.Fatalf("submit of %q = %q, want invalid", name, reply)
	}
	// An invalid folder stays on disk and in the next submit's reply: clear it.
	if err := os.RemoveAll(filepath.Join(f.folder, "proofs", slug)); err != nil {
		t.Fatal(err)
	}
	f.submit(t)
	delete(f.last, name)
	return reply
}

// edit rewrites an accepted proof as agent session-2; the edit lands as the current revision.
func (f *fixture) edit(t *testing.T, name string, steps ...map[string]any) saved {
	t.Helper()
	slug := f.write(t, name, steps)
	reply := f.submitAs(t, "session-2")
	return saved{ID: f.idOf(t, name), Slug: slug, Name: name, Reply: reply}
}

// newest saves a later proof, so every earlier one is older.
func (f *fixture) newest(t *testing.T) {
	t.Helper()
	f.save(t, "Newest", keyValueStep("latest"))
}

func (f *fixture) proofs(t *testing.T) []adewire.TaskProof {
	t.Helper()
	res, err := f.app.W.AdeTask.TaskProofs(ctx, adewire.TaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Proofs
}

func (f *fixture) idOf(t *testing.T, name string) string {
	t.Helper()
	for _, p := range f.proofs(t) {
		if p.Name == name {
			return p.ProofID
		}
	}
	t.Fatalf("no proof named %q in %+v", name, f.proofs(t))
	return ""
}

func tableStep(desc string) map[string]any {
	return map[string]any{
		"description": desc, "view": "table", "query": "select id, name, tags from orders", "language": "sql", "source": "postgres",
		"data": map[string]any{
			"columns": []any{map[string]any{"name": "id"}, map[string]any{"name": "name"}, map[string]any{"name": "tags", "type": "json"}},
			"rows":    []any{[]any{1, "alpha", []any{"a", "b"}}, []any{2, nil, nil}, []any{9007199254740993, "<b>bold</b>", map[string]any{"k": 1}}},
		},
	}
}

func documentStep(desc string) map[string]any {
	return map[string]any{
		"description": desc, "view": "document", "source": "elasticsearch", "language": "json",
		"query": `{"query":{"match_all":{}}}`,
		"data": map[string]any{"documents": []any{
			map[string]any{"body": map[string]any{"z": 1, "a": map[string]any{"nested": true}}},
			map[string]any{"id": "doc-b", "body": map[string]any{"title": "Second"}},
		}},
	}
}

func keyValueStep(desc string) map[string]any {
	return map[string]any{
		"description": desc, "view": "keyvalue",
		"data": map[string]any{"entries": []any{
			map[string]any{"field": "status", "value": "ok"},
			map[string]any{"field": "latencyMs", "value": 12.5},
		}},
	}
}

func session(t *testing.T, app *wireapp.App, id string) proof.Detail {
	t.Helper()
	d, err := app.W.Proof.Session(bridge.ProofSessionArgs{SessionID: id})
	if err != nil {
		t.Fatalf("Session(%s): %v", id, err)
	}
	return d
}
