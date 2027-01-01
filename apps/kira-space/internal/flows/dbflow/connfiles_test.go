package dbflow

import (
	"bytes"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	fileSecret = "pw-connection-files-5d2"
	waitFor    = 5 * time.Second
)

// connectionNamed returns the listed connection with id.
func connectionNamed(t *testing.T, app *wireapp.App, id string) (model.ConnectionSummary, bool) {
	t.Helper()
	list, err := app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range list {
		if c.ID == id {
			return c, true
		}
	}
	return model.ConnectionSummary{}, false
}

func fileProblem(t *testing.T, app *wireapp.App, file string) *configfs.ViewProblem {
	t.Helper()
	v, err := app.W.ConnectionConfig.View()
	if err != nil {
		t.Fatal(err)
	}
	for _, f := range v.Files {
		if f.File == file {
			return f.Problem
		}
	}
	return nil
}

// Contract connection-files, read by tests/ui/connection-files.spec.ts: a connection is a file.
func TestConnectionConfigFile(t *testing.T) {
	app := wireapp.New(t)
	const sc = "connection-files"
	cfg := app.W.ConnectionConfig
	paths := flowtest.Replace(app.SpaceHome, "<home>")
	dbPath := newSQLiteFile(t)
	times := flowtest.Mask("createdAt", "updatedAt")
	dbFile := flowtest.Replace(dbPath, "<db>")

	// 1. Creating a connection writes its file.
	conn := createConn(t, app, sqliteInput("Local", dbPath))
	if conn.File != "local.yaml" {
		t.Fatalf("file = %q, want local.yaml", conn.File)
	}
	file := filepath.Join(app.ConfigDir("connections"), conn.File)
	if _, err := fileservice.Host().Stat(file); err != nil {
		t.Fatalf("connection file missing: %v", err)
	}
	list, err := app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "ConnectionsService.List", list, times, dbFile)
	view, err := cfg.View()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "ConnectionConfigService.View", view, paths)

	text, err := fileservice.Host().ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	edited := strings.NewReplacer("name: Local", "name: Local (edited)", "color: blue", "color: green").Replace(string(text))
	if edited == string(text) {
		t.Fatalf("the edit changed nothing in:\n%s", text)
	}
	if err := fileservice.Host().WriteFile(file, []byte(edited), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		c, ok := connectionNamed(t, app, conn.ID)
		return ok && c.Name == "Local (edited)" && c.Color == "green"
	})
	list, err = app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "ConnectionsService.List#edited", list, times, dbFile)

	bad := strings.Replace(edited, "kind: sqlite", "kind: nosuchkind", 1)
	if err := fileservice.Host().WriteFile(file, []byte(bad), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) != nil })
	if p := fileProblem(t, app, conn.File); p.Line == 0 || p.Message == "" {
		t.Errorf("problem = %+v, want a line and a message", p)
	}
	view, err = cfg.View()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "ConnectionConfigService.View#bad", view, paths)
	if c, _ := connectionNamed(t, app, conn.ID); c.Name != "Local (edited)" || c.Color != "green" {
		t.Errorf("row after the bad edit = %+v, want the last good name and color", c)
	}
	_, err = app.W.Filters.Replace(bridge.FiltersReplaceArgs{ConnectionID: conn.ID, Visibility: model.TreeVisibility{HiddenKinds: []string{"view"}}})
	if ie := testx.AsIpcErr(t, err); ie.Code != "E_BAD_REQUEST" {
		t.Errorf("Filters.Replace on a broken file = %v, want E_BAD_REQUEST", ie)
	}
	if err := fileservice.Host().WriteFile(file, []byte(edited), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) == nil })

	// Not YAML: same, a problem with a line.
	if err := fileservice.Host().WriteFile(file, []byte("name: [unclosed\nkind: sqlite\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) != nil })
	if p := fileProblem(t, app, conn.File); p.Line == 0 || p.Message == "" {
		t.Errorf("problem for invalid YAML = %+v, want a line and a message", p)
	}
	if c, _ := connectionNamed(t, app, conn.ID); c.Name != "Local (edited)" || c.Color != "green" {
		t.Errorf("row after invalid YAML = %+v, want the last good name and color", c)
	}
	if err := fileservice.Host().WriteFile(file, []byte(edited), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) == nil })

	// 4. The left panel filters live in the file.
	vis := model.TreeVisibility{HiddenKinds: []string{"view"}, HiddenPaths: []string{"main"}}
	got, err := app.W.Filters.Replace(bridge.FiltersReplaceArgs{ConnectionID: conn.ID, Visibility: vis})
	if err != nil || len(got.HiddenKinds) != 1 || got.HiddenKinds[0] != "view" {
		t.Fatalf("Filters.Replace = %+v (%v)", got, err)
	}
	app.Contract(t, sc, "FiltersService.Replace", got)
	if b, _ := fileservice.Host().ReadFile(file); !strings.Contains(string(b), "hidden_kinds") || !strings.Contains(string(b), "(edited)") {
		t.Errorf("file after Filters.Replace lost the filters or the edit:\n%s", b)
	}

	// 5) File editor save: stale base hash refused.
	detail, err := cfg.File(bridge.ConnectionFileArgs{File: conn.File})
	if err != nil || detail.ID != conn.ID || !detail.Editable {
		t.Fatalf("File = %+v (%v)", detail, err)
	}
	renamed := strings.Replace(detail.Text, "name: Local (edited)", "name: Local saved", 1)
	_, err = cfg.SaveFile(bridge.ConnectionSaveFileArgs{File: conn.File, Text: renamed, BaseHash: "stale"})
	if ie := testx.AsIpcErr(t, err); ie.Code != "E_CONFLICT" {
		t.Errorf("SaveFile with a stale hash = %v, want E_CONFLICT", ie)
	}
	saved, err := cfg.SaveFile(bridge.ConnectionSaveFileArgs{File: conn.File, Text: renamed, BaseHash: detail.Hash})
	if err != nil || saved.Problem != nil {
		t.Fatalf("SaveFile = %+v (%v)", saved, err)
	}
	if c, _ := connectionNamed(t, app, conn.ID); c.Name != "Local saved" {
		t.Errorf("name after SaveFile = %q, want Local saved", c.Name)
	}

	// Not valid UTF-8: the editor opens read-only with no text.
	if err := fileservice.Host().WriteFile(file, []byte(renamed+"# caf\xe9\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) != nil })
	bin, err := cfg.File(bridge.ConnectionFileArgs{File: conn.File})
	if err != nil || bin.Editable || bin.Text != "" || bin.Problem == nil || !bin.LastGood || bin.Hash == "" {
		t.Fatalf("File on non-UTF-8 = %+v (%v), want read-only, no text, a problem, last good and a hash", bin, err)
	}
	app.Contract(t, sc, "ConnectionConfigService.File#nonUtf8", bin, paths, flowtest.Mask("hash"))
	if err := fileservice.Host().WriteFile(file, []byte(renamed), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, conn.File) == nil })

	dup, err := app.W.Connections.Duplicate(bridge.ConnectionsIDArgs{ID: conn.ID})
	if err != nil || dup.File != "local-copy.yaml" {
		t.Fatalf("Duplicate = %+v (%v), want local-copy.yaml", dup, err)
	}
	if err := fileservice.Host().Remove(filepath.Join(app.ConfigDir("connections"), dup.File)); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { _, ok := connectionNamed(t, app, dup.ID); return !ok })
	if err := app.W.Connections.Delete(bridge.ConnectionsIDArgs{ID: conn.ID}); err != nil {
		t.Fatal(err)
	}
	if _, err := fileservice.Host().Stat(file); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("file after Delete: %v, want it removed", err)
	}
}

func TestConnectionFileSkyColor(t *testing.T) {
	app := wireapp.New(t)
	conn := createConn(t, app, sqliteInput("Sky", newSQLiteFile(t)))
	file := filepath.Join(app.ConfigDir("connections"), conn.File)
	text, err := fileservice.Host().ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	edited := strings.Replace(string(text), "color: blue", "color: sky", 1)
	if edited == string(text) {
		t.Fatalf("the edit changed nothing in:\n%s", text)
	}
	if err := fileservice.Host().WriteFile(file, []byte(edited), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		c, ok := connectionNamed(t, app, conn.ID)
		return ok && c.Color == "sky"
	})
	if p := fileProblem(t, app, conn.File); p != nil {
		t.Errorf("sky file problem = %+v, want none", p)
	}
}

// Contract connection-files-removed-kind, read by tests/ui/connection-files.spec.ts: a dropped kind
// loads as a file problem.
func TestConnectionRemovedKindFile(t *testing.T) {
	app := wireapp.New(t)
	const sc = "connection-files-removed-kind"
	const name = "logs.yaml"
	file := filepath.Join(app.ConfigDir("connections"), name)
	text := "name: Logs\nkind: kibana\ncolor: blue\nhost: 127.0.0.1\nport: 5601\n"
	if err := fileservice.Host().WriteFile(file, []byte(text), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fileProblem(t, app, name) != nil })
	if p := fileProblem(t, app, name); p.Line != 2 || !strings.Contains(p.Message, "kind must be one of") || strings.Contains(p.Message, "kibana") {
		t.Errorf("problem = %+v, want the kind-enum message on line 2 without kibana", p)
	}
	list, err := app.W.Connections.List()
	if err != nil || len(list) != 0 {
		t.Fatalf("Connections.List = %+v (%v), want none", list, err)
	}
	view, err := app.W.ConnectionConfig.View()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "ConnectionConfigService.View", view, flowtest.Replace(app.SpaceHome, "<home>"))
	if err := app.W.ConnectionConfig.DeleteFile(bridge.ConnectionFileArgs{File: name}); err != nil {
		t.Fatalf("DeleteFile: %v", err)
	}
	if _, err := fileservice.Host().Stat(file); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("file after DeleteFile: %v, want it removed", err)
	}
}

// Contract connection-secrets, read by tests/ui/studio/secrets.spec.ts: only Reveal returns a
// secret.
func TestConnectionSecrets(t *testing.T) {
	app := wireapp.New(t)
	const sc = "connection-secrets"
	cfg := app.W.ConnectionConfig
	in := sqliteInput("Pg", "")
	in.Kind, in.Database = "postgres", new("app")
	in.Host, in.Port, in.Username = new("127.0.0.1"), new(5432), new("kira")
	in.Password = new(fileSecret)
	conn := createConn(t, app, in)

	file := filepath.Join(app.ConfigDir("connections"), conn.File)
	b, err := fileservice.Host().ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(b), fileSecret) || !strings.Contains(string(b), "${secret:pg.password}") {
		t.Fatalf("file must name the secret and not hold it:\n%s", b)
	}

	view, err := cfg.View()
	if err != nil {
		t.Fatal(err)
	}
	want := connfiles.SecretView{Kind: connfiles.KindPassword, Name: "pg.password", Set: true, Referenced: true}
	if len(view.Secrets) != 1 || view.Secrets[0] != want {
		t.Fatalf("secrets = %+v, want %+v", view.Secrets, want)
	}
	app.Contract(t, sc, "ConnectionConfigService.View", view, flowtest.Replace(app.SpaceHome, "<home>"))
	if j, _ := json.Marshal(view); strings.Contains(string(j), fileSecret) {
		t.Fatal("View carries the secret value")
	}

	reveal := func() connections.RevealResult {
		return app.W.Connections.Reveal(bridge.ConnectionsRevealArgs{ID: conn.ID, Confirmed: true})
	}
	if r := reveal(); r.Outcome != "revealed" || r.Password == nil || *r.Password != fileSecret {
		t.Fatalf("Reveal = %+v, want the password", r)
	}

	// Rotating the secret leaves the file alone.
	before, _ := fileservice.Host().ReadFile(file)
	if _, err := cfg.SetSecret(bridge.ConnectionSecretArgs{Kind: connfiles.KindPassword, Name: "pg.password", Value: "rotated"}); err != nil {
		t.Fatal(err)
	}
	if after, _ := fileservice.Host().ReadFile(file); !bytes.Equal(after, before) {
		t.Errorf("SetSecret rewrote the file:\n%s", after)
	}
	if r := reveal(); r.Password == nil || *r.Password != "rotated" {
		t.Fatalf("Reveal after SetSecret = %+v, want rotated", r)
	}

	dropSecret(t, app, "pg.password")
	view, err = cfg.View()
	if err != nil {
		t.Fatal(err)
	}
	if len(view.Secrets) != 1 || view.Secrets[0].Set || !view.Secrets[0].Referenced {
		t.Fatalf("secrets after delete = %+v, want pg.password unset but referenced", view.Secrets)
	}
	app.Contract(t, sc, "ConnectionConfigService.View#unset", view, flowtest.Replace(app.SpaceHome, "<home>"))
	st, err := app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn.ID})
	if err == nil && (st.Status != "error" || st.Error == nil || !strings.Contains(*st.Error, "pg.password")) {
		t.Fatalf("Connect with an unset secret = %+v, want an error state naming pg.password", st)
	}
	if err != nil && !strings.Contains(err.Error(), "pg.password") {
		t.Fatalf("Connect with an unset secret = %v, want it to name pg.password", err)
	}

	if _, err := cfg.SetSecret(bridge.ConnectionSecretArgs{Kind: "bogus", Name: "x", Value: "v"}); testx.AsIpcErr(t, err).Code != "E_CONTRACT" {
		t.Errorf("SetSecret with an unknown kind = %v, want a contract error", err)
	}
}

// A duplicate owns its secret; the name outlives a file rename, so duplicating never overwrites it.
func TestConnectionDuplicateKeepsRenamedFileSecret(t *testing.T) {
	app := wireapp.New(t)
	in := sqliteInput("Pg", "")
	in.Kind, in.Database = "postgres", new("app")
	in.Host, in.Port, in.Username = new("127.0.0.1"), new(5432), new("kira")
	in.Password = new(fileSecret)
	conn := createConn(t, app, in)
	dup, err := app.W.Connections.Duplicate(bridge.ConnectionsIDArgs{ID: conn.ID})
	if err != nil {
		t.Fatal(err)
	}
	password := func(id string) string {
		r := app.W.Connections.Reveal(bridge.ConnectionsRevealArgs{ID: id, Confirmed: true})
		if r.Password == nil {
			t.Fatalf("Reveal %s = %+v, want a password", id, r)
		}
		return *r.Password
	}
	if got := password(dup.ID); got != fileSecret {
		t.Fatalf("duplicate password = %q, want the original's", got)
	}
	if err := app.W.Connections.UpdateCredentials(bridge.ConnectionsCredentialsArgs{ID: dup.ID, Password: new("staging")}); err != nil {
		t.Fatal(err)
	}
	if got := password(conn.ID); got != fileSecret {
		t.Errorf("original password = %q after the copy changed, want unchanged", got)
	}
	if got := password(dup.ID); got != "staging" {
		t.Errorf("duplicate password = %q, want staging", got)
	}
	dir := app.ConfigDir("connections")
	if err := fileservice.Host().Rename(filepath.Join(dir, dup.File), filepath.Join(dir, "staging.yaml"), fileservice.RenameOptions{}); err != nil {
		t.Fatal(err)
	}
	var staging model.ConnectionSummary
	testx.WaitUntil(t, waitFor, func() bool {
		list, _ := app.W.Connections.List()
		for _, c := range list {
			if c.File == "staging.yaml" {
				staging = c
				return true
			}
		}
		return false
	})
	again, err := app.W.Connections.Duplicate(bridge.ConnectionsIDArgs{ID: conn.ID})
	if err != nil {
		t.Fatal(err)
	}
	if again.File == dup.File {
		t.Errorf("second duplicate reused %s, whose secret the renamed file still names", dup.File)
	}
	if got := password(staging.ID); got != "staging" {
		t.Errorf("renamed file password = %q, want staging", got)
	}
}
