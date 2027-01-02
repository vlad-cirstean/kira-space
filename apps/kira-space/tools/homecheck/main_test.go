package main

import (
	"bytes"
	"crypto/sha256"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/filelock"
)

func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }

// unpacked is the home of the oldest release, as a user's copy of it.
func unpacked(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	d := oldhome.Dirs{Root: root, Space: filepath.Join(root, "kira-check"), User: filepath.Join(root, "user"), Work: filepath.Join(root, "work")}
	file, err := oldhome.File(oldhome.Tags[0])
	if err != nil {
		t.Fatal(err)
	}
	if _, err := oldhome.Extract(file, d, time.Now()); err != nil {
		t.Fatal(err)
	}
	return d.Space
}

func sums(t *testing.T, dir string) map[string][32]byte {
	t.Helper()
	out := map[string][32]byte{}
	err := filepath.WalkDir(dir, func(p string, d os.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		b, err := os.ReadFile(p)
		out[p] = sha256.Sum256(b)
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	return out
}

func TestCountsOldHome(t *testing.T) {
	home := unpacked(t)
	t.Setenv("KIRA_SPACE_HOME", filepath.Join(t.TempDir(), "live"))
	state, err := oldhome.Read(home)
	if err != nil {
		t.Fatal(err)
	}

	// After Read, which leaves SQLite's side files.
	given := sums(t, home)

	var stdout, stderr bytes.Buffer
	if code := run([]string{"--backend", rig.Headless.Path(t), home}, &stdout, &stderr); code != 0 {
		t.Fatalf("exit %d\n%s%s", code, stdout.String(), stderr.String())
	}
	out := stdout.String()
	for _, want := range []string{"kira.db: version 140 -> ", "review.db: version 8 -> 9", "unexplained differences: 0"} {
		if !strings.Contains(out, want) {
			t.Errorf("no %q in:\n%s", want, out)
		}
	}
	for _, private := range []string{"sample", "Sample", "example.test", home} {
		if strings.Contains(out, private) {
			t.Errorf("the output holds %q:\n%s", private, out)
		}
	}
	for name, table := range state.Tables {
		for key := range table.Rows {
			if len(key) >= 16 && strings.Contains(out, key) {
				t.Errorf("the output holds a key of %s", name)
			}
		}
	}
	after := sums(t, home)
	if len(after) != len(given) {
		t.Errorf("the given folder has %d files, had %d", len(after), len(given))
	}
	for name, sum := range given {
		if after[name] != sum {
			t.Errorf("%s changed", name)
		}
	}
}

func TestRefuses(t *testing.T) {
	live := unpacked(t)
	t.Setenv("KIRA_SPACE_HOME", live)
	link := filepath.Join(t.TempDir(), "link")
	if err := os.Symlink(live, link); err != nil {
		t.Fatal(err)
	}
	held := unpacked(t)
	lock, ok, err := filelock.TryLock(filepath.Join(held, "app.lock"))
	if err != nil || !ok {
		t.Fatal(ok, err)
	}
	defer func() { _ = lock.Close() }()

	const running = "a running Kira Space holds this folder"
	for name, c := range map[string]struct{ folder, says string }{
		"live":         {live, errLive.Error()},
		"link to live": {link, errLive.Error()},
		"inside live":  {filepath.Join(live, "config"), errLive.Error()},
		"held":         {held, running},
		"no database":  {t.TempDir(), "the folder has no kira.db"},
	} {
		var stdout, stderr bytes.Buffer
		code := run([]string{"--backend", "never-run", c.folder}, &stdout, &stderr)
		if code != 2 || stdout.Len() > 0 || stderr.String() != "homecheck: "+c.says+"\n" {
			t.Errorf("%s: exit %d, printed %q, %q", name, code, stdout.String(), stderr.String())
		}
	}
}

func TestUnexplainedNamesNothing(t *testing.T) {
	report := oldhome.Report{Differences: []oldhome.Difference{
		{Table: "connections", Key: "secret-key", Column: "name", Old: "secret-old", New: "secret-new", What: "changed"},
		{Table: "config/connections/secret-file.yaml", What: "lost file"},
	}}
	state := &oldhome.State{Versions: map[string]int{}, Tables: map[string]*oldhome.Table{}}
	var out bytes.Buffer
	print(&out, state, state, report)
	details := filepath.Join(t.TempDir(), "details")
	if err := writeDetails(details, report); err != nil {
		t.Fatal(err)
	}
	written, err := os.ReadFile(details)
	if err != nil {
		t.Fatal(err)
	}
	for _, text := range []string{out.String(), string(written)} {
		if strings.Contains(text, "secret") {
			t.Errorf("names a value:\n%s", text)
		}
		if !strings.Contains(text, "connections") {
			t.Errorf("does not name the table:\n%s", text)
		}
	}
	if !strings.Contains(out.String(), "1 unexplained\n") {
		t.Errorf("the file is not counted:\n%s", out.String())
	}
}
