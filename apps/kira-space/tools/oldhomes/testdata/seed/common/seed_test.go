package seedhome_test

import (
	"context"
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// arg decodes a bound method's argument from JSON, so one source compiles against every tag:
// fields a tag does not have are ignored.
func arg[T any](t *testing.T, doc string) T {
	t.Helper()
	var v T
	if err := json.Unmarshal([]byte(doc), &v); err != nil {
		t.Fatalf("argument %s: %v", doc, err)
	}
	return v
}

func must[T any](t *testing.T) func(T, error) T {
	return func(v T, err error) T {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
		return v
	}
}

func quote(s string) string {
	b, _ := json.Marshal(s)
	return string(b)
}

// TestSeed uses the app as a user does, restarts it for the rows written at start, quits, fills
// what no call reaches, and copies the home out.
func TestSeed(t *testing.T) {
	out := os.Getenv("KIRA_SEED_OUT")
	if out == "" {
		t.Skip("KIRA_SEED_OUT is not set")
	}
	app := flowharness.New(t)
	ctx := context.Background()

	repo := app.NewRepo("sample-app")
	repo.Commit("first", map[string]string{"README.md": "Sample app\n", "a.txt": "one\ntwo\nthree\nfour\n"})
	repo.Branch("feature/sample", "main")
	repo.Checkout("feature/sample")
	tip := repo.Commit("sample change", map[string]string{"a.txt": "one\n2\nthree\nfour\nfive\n", "b.txt": "b\n"})
	repo.Checkout("main")
	other := app.NewRepo("sample-lib")
	other.Commit("first", map[string]string{"lib.txt": "lib\n"})

	must[any](t)(app.W.Settings.Set(arg[bridge.SettingsSetArgs](t, `{"patch":{"appearance":{"fontSize":14,"wordWrap":true}}}`)))

	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	lib, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: other.Dir})
	if err != nil {
		t.Fatal(err)
	}

	var taskIDs []string
	for _, doc := range []string{
		`{"title":"Sample task","notes":"First note of the sample task","codeRepoIds":[` + quote(rec.ID) + `],"day":"2026-03-02"}`,
		`{"title":"Sample follow up","codeRepoIds":[` + quote(rec.ID) + `,` + quote(lib.ID) + `]}`,
		`{"title":"Sample archived work","codeRepoIds":[]}`,
	} {
		task, err := app.W.AdeTask.CreateTask(ctx, arg[adewire.CreateTaskArgs](t, doc))
		if err != nil {
			t.Fatal(err)
		}
		taskIDs = append(taskIDs, task.ID)
	}

	seedConnections(t, app)
	seedAPI(t, app)
	seedScripts(t, app)
	seedReview(t, app, repo.Dir, tip)

	app.Restart()
	must[any](t)(app.W.AdeTask.Board(ctx))
	root := app.Root
	spaceHome, userHome, work := app.SpaceHome, app.Home, app.Work
	app.Quit(t)

	fillHome(t, spaceHome, root, taskIDs)

	for name, dir := range map[string]string{"space": spaceHome, "home": userHome, "work": work} {
		copyTree(t, dir, filepath.Join(out, name))
	}
	if err := os.WriteFile(filepath.Join(out, "root.txt"), []byte(root), 0o600); err != nil {
		t.Fatal(err)
	}
}

func seedConnections(t *testing.T, app *flowharness.App) {
	t.Helper()
	dir := filepath.Join(app.Work, "data")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	file := filepath.Join(dir, "sample.db")
	db, err := sqlitex.Open(file)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT, email TEXT)`); err != nil {
		t.Fatal(err)
	}
	if err := db.Close(); err != nil {
		t.Fatal(err)
	}
	open := `"mcpEnabled":true,"mcpReadMode":"allow","mcpWriteMode":"prompt","mcpDdlMode":"deny","mcpMaskedMode":"inherit"`
	closed := `"mcpEnabled":true,"mcpReadMode":"deny","mcpWriteMode":"deny","mcpDdlMode":"deny","mcpMaskedMode":"inherit"`
	server := func(kind, port, extra string) string {
		return `"kind":"` + kind + `","mode":"fields","host":"db.example.test","port":` + port + extra
	}
	cons := []struct {
		name, fields, password string
		masked, review         bool
	}{
		{"Sample SQLite", `"kind":"sqlite","mode":"fields","database":` + quote(file) + `,` + open, "", true, false},
		{"Sample Postgres", server("postgres", "5432", `,"database":"sample","username":"reader",`+open), "sample-password-1", true, false},
		{"Sample Postgres free", server("postgres", "5433", `,"database":"sample","username":"reader",`+open), "sample-password-2", false, false},
		{"Sample MySQL", server("mysql", "3306", `,"database":"sample","username":"reader",`+open+`,"mcpTables":["sample.people"]`), "sample-password-3", false, false},
		{"Sample MariaDB", server("mariadb", "3307", `,"database":"sample","username":"reader",`+open+`,"maskReviewOn":true`), "", false, true},
		{"Sample ClickHouse", server("clickhouse", "8123", `,"database":"sample","username":"reader",`+closed), "", true, false},
		{"Sample MongoDB", server("mongodb", "27017", `,"database":"sample",`+open), "", true, false},
		{"Sample MongoDB free", server("mongodb", "27018", `,"database":"sample",`+open), "", false, false},
		{"Sample Redis", server("redis", "6379", `,`+open), "sample-password-4", true, false},
		{"Sample Redis free", server("redis", "6380", `,`+open), "", false, false},
	}
	for _, c := range cons {
		doc := `{"name":` + quote(c.name) + `,"color":"blue",` + c.fields
		if c.password != "" {
			doc += `,"password":` + quote(c.password)
		}
		doc += `}`
		conn, err := app.W.Connections.Create(arg[bridge.ConnectionsCreateArgs](t, doc))
		if err != nil {
			t.Fatalf("connection %s: %v", c.name, err)
		}
		if c.masked {
			if _, err := app.W.MaskRules.Upsert(arg[bridge.MaskRulesUpsertArgs](t, `{"connectionId":`+quote(conn.ID)+
				`,"fields":{"tableName":"people","columnName":"email","kind":"email","keepHint":true,"correlate":true}}`)); err != nil {
				t.Logf("mask rule on %s: %v", c.name, err)
			}
		}
		if c.name == "Sample SQLite" {
			if _, err := app.W.Queries.SaveConsole(arg[bridge.QueriesSaveConsoleArgs](t, `{"connectionId":`+quote(conn.ID)+
				`,"path":"main","name":"Sample query","body":{"text":"SELECT 1"},"pinned":true}`)); err != nil {
				t.Fatal(err)
			}
		}
	}
}

func seedAPI(t *testing.T, app *flowharness.App) {
	t.Helper()
	col, err := app.W.Collections.CreateCollection(arg[bridge.CollectionsCreateCollectionArgs](t, `{"name":"Sample API"}`))
	if err != nil {
		t.Fatal(err)
	}
	request := `{"method":"GET","url":"https://api.example.test/things","headers":[{"name":"Accept","value":"application/json","enabled":true,"description":""}],"bodyMode":"none","body":"","code":"","codeLanguage":"json"}`
	if _, err := app.W.Collections.CreateItem(arg[bridge.CollectionsCreateItemArgs](t, `{"collectionId":`+quote(col.ID)+
		`,"kind":"request","name":"List things","request":`+request+`}`)); err != nil {
		t.Fatal(err)
	}
	env, err := app.W.Environments.Create(arg[bridge.EnvironmentsCreateArgs](t, `{"name":"Sample staging","description":"Invented","color":"green"}`))
	if err != nil {
		t.Fatal(err)
	}
	for scope, owner := range map[string]string{"collection": col.ID, "environment": env.ID} {
		edits := `{"edits":[{"scope":"` + scope + `","ownerId":` + quote(owner) + `,"op":"set","name":"baseUrl","value":"https://api.example.test"},` +
			`{"scope":"` + scope + `","ownerId":` + quote(owner) + `,"op":"set","name":"apiToken","secretValue":"sample-token-` + scope + `"}]}`
		if _, err := app.W.VariablesEdit.Edit(arg[bridge.VariablesEditArgs](t, edits)); err != nil {
			t.Fatalf("variables %s: %v", scope, err)
		}
	}
	if err := app.W.Environments.SetActive(arg[bridge.EnvironmentsIDArgs](t, `{"id":`+quote(env.ID)+`}`)); err != nil {
		t.Fatal(err)
	}
}

func seedScripts(t *testing.T, app *flowharness.App) {
	t.Helper()
	if _, err := app.W.CustomScripts.Create(arg[bridge.CustomScriptsCreateArgs](t,
		`{"fields":{"name":"Sample script","command":"echo sample","color":"blue","collection":"Samples","kind":"script","dirMode":"kira"}}`)); err != nil {
		t.Fatal(err)
	}
}

func seedReview(t *testing.T, app *flowharness.App, dir, tip string) {
	t.Helper()
	gs := app.OpenGitStream()
	var open gitrpc.RepoOpenResult
	gs.MustRequest("repo.open", map[string]any{"path": dir}, &open)
	if open.Repo == nil {
		t.Fatalf("repo.open: %+v", open)
	}
	id := open.Repo.RepoID
	lines := func(a, b int) gitreview.LineRange { return gitreview.LineRange{Start: a, End: b} }
	for _, c := range []gitrpc.ReviewCommentAddParams{
		{Path: "a.txt", Range: lines(2, 2), Body: "Use the word here"},
		{Path: "a.txt", Range: lines(5, 5), Body: "Why this line?", Kind: "question"},
		{Path: "b.txt", Range: lines(1, 1), Body: "Name this file better"},
	} {
		c.RepoID, c.Branch, c.At = id, "feature/sample", tip
		var res gitrpc.ReviewCommentAddResult
		gs.MustRequest("review.comment.add", c, &res)
	}
	var mark gitrpc.ReviewMarkResult
	gs.MustRequest("review.mark", gitrpc.ReviewMarkParams{RepoID: id, Branch: "feature/sample", Path: "b.txt", Reviewed: true}, &mark)
	gs.MustRequest("review.mark", gitrpc.ReviewMarkParams{
		RepoID: id, Branch: "feature/sample", Path: "a.txt", Reviewed: true, Ranges: []gitreview.LineRange{lines(1, 2)},
	}, &mark)
}

// copyTree copies regular files and symlinks; sockets, locks, logs and git's sample hooks stay.
func copyTree(t *testing.T, src, dst string) {
	t.Helper()
	err := filepath.WalkDir(src, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(src, p)
		name := d.Name()
		if d.IsDir() && (name == "logs" || name == "hooks" || name == "bin" || name == ".cache") {
			return filepath.SkipDir
		}
		if d.IsDir() {
			return os.MkdirAll(filepath.Join(dst, rel), 0o755)
		}
		if !d.Type().IsRegular() || strings.HasSuffix(name, ".lock") || strings.HasSuffix(name, ".sock") {
			return nil
		}
		b, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		info, err := d.Info()
		if err != nil {
			return err
		}
		return os.WriteFile(filepath.Join(dst, rel), b, info.Mode().Perm())
	})
	if err != nil {
		t.Fatal(err)
	}
}
