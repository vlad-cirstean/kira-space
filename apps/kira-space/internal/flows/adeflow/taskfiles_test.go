package adeflow_test

import (
	"errors"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filesearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Backend half of the task Files tab; Contract ade-task-files: tests/ui/ade-v2-task-files.spec.ts
// reads these answers as its mock.
const taskFilesScenario = "ade-task-files"

func TestTaskFiles(t *testing.T) {
	f, br := doneFixture(t, "feat/api-files")
	app, wt := f.app, br.Worktree
	if err := os.MkdirAll(filepath.Join(wt, "src"), 0o755); err != nil {
		t.Fatal(err)
	}
	writeIn(t, wt, "README.md", "# Readme\nthe needle is here\n")
	writeIn(t, wt, filepath.Join("src", "a.go"), "package a\n\n// needle\n")
	if err := os.Symlink(t.TempDir(), filepath.Join(wt, "escape")); err != nil {
		t.Fatal(err)
	}
	branch := adewire.BranchArgs{BranchID: br.ID}
	mask := flowtest.Replace(wt, "<worktree>")

	rootArgs := bridge.AdeTaskFilesDirArgs{BranchID: br.ID}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFiles", rootArgs)
	list := taskDir(t, app, rootArgs)
	if got, want := entryNames(list), diskNames(t, wt); !slices.Equal(got, want) {
		t.Fatalf("root = %v, want the disk's %v", got, want)
	}
	byName := map[string]bool{}
	for _, e := range list.Entries {
		byName[e.Name] = e.Dir
	}
	if !byName["src"] || byName["escape"] || byName["README.md"] {
		t.Fatalf("entry kinds = %v, want src a folder, the escape symlink and README.md files", byName)
	}
	if list.Root != wt || list.Main {
		t.Fatalf("root = %q main = %v, want %q and false", list.Root, list.Main, wt)
	}
	app.Contract(t, taskFilesScenario, "list", list, mask)

	srcArgs := bridge.AdeTaskFilesDirArgs{BranchID: br.ID, Dir: "src"}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFiles#src", srcArgs)
	src := taskDir(t, app, srcArgs)
	if got := entryNames(src); !slices.Equal(got, []string{"a.go"}) {
		t.Fatalf("src = %v, want a.go", got)
	}
	app.Contract(t, taskFilesScenario, "list#src", src, mask)
	for _, bad := range []string{"escape", "../x"} {
		_, err := app.W.AdeTask.TaskFiles(ctx, bridge.AdeTaskFilesDirArgs{BranchID: br.ID, Dir: bad})
		if errCode(err) != "E_BAD_REQUEST" {
			t.Fatalf("list %q = %v, want E_BAD_REQUEST", bad, err)
		}
	}

	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFilesStatus", branch)
	status, err := app.W.AdeTask.TaskFilesStatus(ctx, branch)
	if err != nil {
		t.Fatal(err)
	}
	if status.Status["README.md"] == "" || status.Status["base.txt"] != "" {
		t.Fatalf("status = %v, want README.md marked and base.txt clean", status.Status)
	}
	app.Contract(t, taskFilesScenario, "status", status)

	// A linked worktree's .git is a one-line pointer file; it lists and reads like any file.
	if byName[".git"] {
		t.Fatalf(".git listed as a folder, want the linked worktree's pointer file")
	}
	// It reads, flagged read only: the viewer shows it, nothing edits it.
	// bytes masked: pointer length depends on the random temp root name.
	ptr, err := app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: ".git"})
	if err != nil || ptr.Kind != "found" || !strings.HasPrefix(ptr.Text, "gitdir:") || !ptr.ReadOnly {
		t.Fatalf("read .git = %+v, %v, want the read-only gitdir pointer", ptr, err)
	}
	app.Contract(t, taskFilesScenario, "read#gitFile", ptr, flowtest.Mask("text", "stat", "bytes"))

	readArgs := bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "README.md"}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFileRead", readArgs)
	read, err := app.W.AdeTask.TaskFileRead(ctx, readArgs)
	if err != nil || read.Kind != "found" || read.Text != "# Readme\nthe needle is here\n" {
		t.Fatalf("read = %+v, %v", read, err)
	}
	app.Contract(t, taskFilesScenario, "read", read, mask)

	searchArgs := bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: "w1", Query: "needle"}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFilesSearch", searchArgs)
	if h, err := app.W.AdeTask.TaskFilesSearch(ctx, searchArgs); err != nil || h.SearchID == "" {
		t.Fatalf("search = %+v, %v", h, err)
	}
	waitSearchDone(t, app, "w1")
	found, _, _ := taskSearchHits(t, app, "w1")
	if len(found) != 2 || found["README.md"][0] != 2 || found["src/a.go"][0] != 3 {
		t.Fatalf("search hits = %v, want README.md:2 and src/a.go:3", found)
	}
	for _, line := range strings.Split(gitOut(t, wt, "grep", "-n", "--untracked", "needle"), "\n") {
		parts := strings.SplitN(line, ":", 3)
		n, _ := strconv.Atoi(parts[1])
		if !slices.Contains(found[parts[0]], n) {
			t.Fatalf("git grep hit %s:%d missing from %v", parts[0], n, found)
		}
	}
	app.Contract(t, taskFilesScenario, "search", found)

	for _, bad := range []string{"../x", "escape"} {
		_, err := app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: bad})
		if errCode(err) != "E_BAD_REQUEST" {
			t.Fatalf("read %q = %v, want E_BAD_REQUEST", bad, err)
		}
	}
	_, err = app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "../x"})
	app.Contract(t, taskFilesScenario, "refusal", map[string]string{"code": errCode(err), "message": errMessage(err)})

	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFileReveal#root", bridge.AdeTaskFileArgs{BranchID: br.ID})
	if err := app.W.AdeTask.TaskFileReveal(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.AdeTask.TaskFileReveal(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "src/a.go"}); err != nil {
		t.Fatal(err)
	}
	if got, want := app.FileOpener.RevealedFiles(), []string{wt, filepath.Join(wt, "src", "a.go")}; !slices.Equal(got, want) {
		t.Fatalf("revealed = %v, want %v", got, want)
	}
	if err := app.W.AdeTask.TaskFileReveal(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "nope.txt"}); errCode(err) != "E_NOT_FOUND" {
		t.Fatalf("reveal of a missing file = %v, want E_NOT_FOUND", err)
	}
	goneDir := bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "gone/dir/x.go"}
	if gone, err := app.W.AdeTask.TaskFileRead(ctx, goneDir); err != nil || gone.Kind != "missing" {
		t.Fatalf("read under a deleted directory = %+v, %v, want kind missing", gone, err)
	}
	if err := app.W.AdeTask.TaskFileReveal(ctx, goneDir); errCode(err) != "E_NOT_FOUND" {
		t.Fatalf("reveal under a deleted directory = %v, want E_NOT_FOUND", err)
	}

	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFileOpenInEditor#root", bridge.AdeTaskFileArgs{BranchID: br.ID})
	if err := app.W.AdeTask.TaskFileOpenInEditor(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "src/a.go"}); err != nil {
		t.Fatal(err)
	}
	if got := app.Editor.Opened(); len(got) != 1 || !slices.Equal(got[0], []string{wt, filepath.Join(wt, "src", "a.go")}) {
		t.Fatalf("editor opened = %v, want the worktree and the file", got)
	}
	app.Editor.SetMissing(true)
	err = app.W.AdeTask.TaskFileOpenInEditor(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID})
	if errCode(err) != "E_NOT_FOUND" {
		t.Fatalf("open with VS Code missing = %v, want E_NOT_FOUND", err)
	}
	app.Contract(t, taskFilesScenario, "editorMissing", map[string]string{"code": errCode(err), "message": errMessage(err)})

	l := app.W.AdeTask.TaskFilesLaunchers()
	if l.Reveal != "fileManager" || !l.Editor {
		t.Fatalf("launchers = %+v, want fileManager and an editor on linux", l)
	}
	app.Contract(t, taskFilesScenario, "launchers", l)

	if !holdsFileSession(t, app, br.ID) {
		t.Fatal("no file session after reads")
	}
	if err := archiveConfirmed(t, app, f.taskID); err != nil {
		t.Fatal(err)
	}
	if holdsFileSession(t, app, br.ID) {
		t.Fatal("file session survived the archive")
	}
}

// The window reads disk: ignored files, folders and `.git` list, a symlink is one file; search
// covers all of it.
func TestTaskFilesEnv(t *testing.T) {
	f, br := doneFixture(t, "feat/api-env")
	app, wt := f.app, br.Worktree
	files := map[string]string{
		".gitignore":            ".env*\n!.env.example\nnode_modules/\n*.log\n",
		".env":                  "TOKEN=needle\n",
		".env.local":            "A=1\n",
		".env.example":          "A=\n",
		"svc/.env":              "B=2\n",
		"svc/main.go":           "package svc\n",
		"node_modules/pkg/.env": "needle\n",
		"debug.log":             "needle\n",
	}
	for name, text := range files {
		if err := os.MkdirAll(filepath.Dir(filepath.Join(wt, name)), 0o755); err != nil {
			t.Fatal(err)
		}
		writeIn(t, wt, name, text)
	}
	if err := os.Symlink(".", filepath.Join(wt, "self")); err != nil {
		t.Fatal(err)
	}
	rootArgs := bridge.AdeTaskFilesDirArgs{BranchID: br.ID}
	list := taskDir(t, app, rootArgs)
	if got, want := entryNames(list), diskNames(t, wt); !slices.Equal(got, want) {
		t.Fatalf("root = %v, want the disk's %v", got, want)
	}
	for _, want := range []string{".env", ".env.local", ".env.example", ".gitignore", ".git", "debug.log", "node_modules", "svc", "self"} {
		if !slices.Contains(entryNames(list), want) {
			t.Fatalf("root %v lacks %s", entryNames(list), want)
		}
	}
	app.Contract(t, taskFilesScenario, "list#env", list, flowtest.Replace(wt, "<worktree>"))

	findArgs := bridge.AdeTaskFilesFindArgs{BranchID: br.ID, Query: "ENV"}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFilesFind", findArgs)
	found, err := app.W.AdeTask.TaskFilesFind(ctx, findArgs)
	if err != nil {
		t.Fatal(err)
	}
	var paths []string
	for _, p := range found.Paths {
		paths = append(paths, p.Path)
	}
	sort.Strings(paths)
	want := []string{".env", ".env.example", ".env.local", "node_modules/pkg/.env", "svc/.env"}
	if !slices.Equal(paths, want) {
		t.Fatalf("find ENV = %v, want %v", paths, want)
	}
	gitFound, err := app.W.AdeTask.TaskFilesFind(ctx, bridge.AdeTaskFilesFindArgs{BranchID: br.ID, Query: ".git"})
	if err != nil || len(gitFound.Paths) != 2 || gitFound.Paths[0].Path != ".git" || gitFound.Paths[1].Path != ".gitignore" {
		t.Fatalf("find .git = %+v, %v, want .git and .gitignore", gitFound, err)
	}
	app.Contract(t, taskFilesScenario, "find", found)

	read, err := app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: ".env"})
	if err != nil || read.Kind != "found" || read.Text != "TOKEN=needle\n" {
		t.Fatalf("read .env = %+v, %v", read, err)
	}
	if h, err := app.W.AdeTask.TaskFilesSearch(ctx, bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: "wenv", Query: "needle"}); err != nil || h.SearchID == "" {
		t.Fatalf("search = %+v, %v", h, err)
	}
	waitSearchDone(t, app, "wenv")
	hits, _, _ := taskSearchHits(t, app, "wenv")
	if len(hits) != 3 || !slices.Equal(hits[".env"], []int{1}) || !slices.Equal(hits["node_modules/pkg/.env"], []int{1}) || !slices.Equal(hits["debug.log"], []int{1}) {
		t.Fatalf("search hits = %v, want .env, node_modules/pkg/.env and debug.log at line 1", hits)
	}
}

func taskDir(t *testing.T, app *wireapp.App, args bridge.AdeTaskFilesDirArgs) bridge.AdeTaskFileDir {
	t.Helper()
	l, err := app.W.AdeTask.TaskFiles(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	return l
}

func entryNames(l bridge.AdeTaskFileDir) []string {
	names := make([]string, 0, len(l.Entries))
	for _, e := range l.Entries {
		names = append(names, e.Name)
	}
	return names
}

// diskNames is the oracle: the folder's names on disk.
func diskNames(t *testing.T, dir string) []string {
	t.Helper()
	ents, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, e := range ents {
		names = append(names, e.Name())
	}
	return names
}

// Blame of a worktree line: committed lines match git, an edited line answers the zero sha.
func TestTaskFileBlame(t *testing.T) {
	f, br := doneFixture(t, "feat/api-blame")
	app, wt := f.app, br.Worktree
	writeIn(t, wt, "b.txt", "l1\nl2\nl3\n")
	gitOut(t, wt, "add", "-A")
	gitOut(t, wt, "commit", "-q", "-m", "add b")
	writeIn(t, wt, "b.txt", "l1\nEDIT\nl3\n")
	writeIn(t, wt, "new.txt", "fresh\n")
	blame := func(path string, line int) (porcelain.BlameLine, error) {
		return app.W.AdeTask.TaskFileBlame(ctx, bridge.AdeTaskFileBlameArgs{BranchID: br.ID, Path: path, Line: line})
	}

	app.Contract(t, taskFilesScenario, "args:AdeTaskService.TaskFileBlame", bridge.AdeTaskFileBlameArgs{BranchID: br.ID, Path: "b.txt", Line: 1})
	committed, err := blame("b.txt", 1)
	if err != nil {
		t.Fatal(err)
	}
	var wantSha, wantSummary string
	for i, l := range strings.Split(gitOut(t, wt, "blame", "--line-porcelain", "-L", "1,1", "--", "b.txt"), "\n") {
		if i == 0 {
			wantSha = strings.Fields(l)[0]
		} else if strings.HasPrefix(l, "summary ") {
			wantSummary = strings.TrimPrefix(l, "summary ")
		}
	}
	if committed.SHA != wantSha || committed.Summary != wantSummary || committed.AuthorTimeSeconds <= 0 {
		t.Fatalf("line 1 = %+v, git blame: %s %q", committed, wantSha, wantSummary)
	}
	app.Contract(t, taskFilesScenario, "AdeTaskService.TaskFileBlame#committed", committed, flowtest.Mask("sha", "authorTimeSeconds"))

	uncommitted, err := blame("b.txt", 2)
	if err != nil || uncommitted.SHA != porcelain.UncommittedBlameSHA {
		t.Fatalf("edited line = %+v, %v, want the all-zero sha", uncommitted, err)
	}
	app.Contract(t, taskFilesScenario, "AdeTaskService.TaskFileBlame#uncommitted", uncommitted, flowtest.Mask("authorTimeSeconds"))

	if _, err := blame("new.txt", 1); err == nil {
		t.Fatal("blame of an untracked path succeeded, want an error")
	}
	if _, err := blame("../x", 1); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("blame of ../x = %v, want E_BAD_REQUEST", err)
	}
	if _, err := blame("b.txt", 0); errCode(err) != "E_CONTRACT" {
		t.Fatalf("blame of line 0 = %v, want E_CONTRACT", err)
	}
}

// A row without a worktree blames its repo's main worktree.
func TestTaskFileBlameMainWorktree(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	app, dir := f.app, f.repo.Dir
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	if br.Worktree != "" {
		t.Fatalf("branch = %+v, want no worktree", br)
	}
	commitIn(t, dir, "main.txt")
	got, err := app.W.AdeTask.TaskFileBlame(ctx, bridge.AdeTaskFileBlameArgs{BranchID: br.ID, Path: "main.txt", Line: 1})
	if err != nil || got.Summary != "add main.txt" {
		t.Fatalf("main blame = %+v, %v, want summary %q", got, err, "add main.txt")
	}
}

// A row without a worktree opens its repo's main worktree; a missing main checkout is refused.
func TestTaskFilesMainWorktree(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	app, dir := f.app, f.repo.Dir
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	if br.Name != "" || br.Worktree != "" {
		t.Fatalf("branch = %+v, want no name and no worktree", br)
	}
	if err := os.MkdirAll(filepath.Join(dir, "src"), 0o755); err != nil {
		t.Fatal(err)
	}
	commitIn(t, dir, filepath.Join("src", "main.go"))
	list := taskDir(t, app, bridge.AdeTaskFilesDirArgs{BranchID: br.ID})
	if got, want := entryNames(list), diskNames(t, dir); !slices.Equal(got, want) || !slices.Contains(got, "src") {
		t.Fatalf("root = %v, want the disk's %v", got, want)
	}
	if list.Root != dir || !list.Main {
		t.Fatalf("root = %q main = %v, want %q and true", list.Root, list.Main, dir)
	}
	app.Contract(t, taskFilesScenario, "list#main", list, flowtest.Replace(dir, "<main>"))

	if c, err := app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID, Path: "src/main.go"}); err != nil || c.Kind != "found" {
		t.Fatalf("read = %+v, %v", c, err)
	}
	if err := app.W.AdeTask.TaskFileReveal(ctx, bridge.AdeTaskFileArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	if got := app.FileOpener.RevealedFiles(); !slices.Equal(got, []string{dir}) {
		t.Fatalf("revealed = %v, want %v", got, []string{dir})
	}

	if err := os.RemoveAll(dir); err != nil {
		t.Fatal(err)
	}
	_, err := app.W.AdeTask.TaskFiles(ctx, bridge.AdeTaskFilesDirArgs{BranchID: br.ID})
	if errCode(err) != "E_NOT_FOUND" {
		t.Fatalf("missing main = %v, want E_NOT_FOUND", err)
	}
	app.Contract(t, taskFilesScenario, "noMainWorktree", map[string]string{"code": errCode(err), "message": errMessage(err)})
}

func errMessage(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Message
	}
	return ""
}

// waitSearchDone blocks until the window's search pushed its terminal event.
func waitSearchDone(t *testing.T, app *wireapp.App, window string) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for time.Now().Before(deadline) {
		if _, done, _ := taskSearchHits(t, app, window); done {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatalf("search in window %s never finished", window)
}

// taskSearchHits folds one window's kira:code:search pushes into path-to-lines, total match count
// and whether the terminal event arrived.
func taskSearchHits(t *testing.T, app *wireapp.App, window string) (hits map[string][]int, done bool, total int) {
	t.Helper()
	hits = map[string][]int{}
	for _, ev := range app.Events.Since(0, bridge.ChannelCodeSearch) {
		if ev.Window != window {
			continue
		}
		var p bridge.CodeSearchEvent
		ev.Decode(t, &p)
		for _, fm := range p.Files {
			for _, m := range fm.Matches {
				hits[fm.Path] = append(hits[fm.Path], m.Line)
				total++
			}
		}
		done = done || p.Done
	}
	return hits, done, total
}

// A search finds matches; a bad regex is refused up front, Cancel and Close end it quietly.
func TestTaskFilesSearch(t *testing.T) {
	f, br := doneFixture(t, "feat/api-search")
	app, wt := f.app, br.Worktree
	line := strings.Repeat("x", 80) + " needle\n"
	for i := range 600 {
		dir := filepath.Join(wt, "d"+strconv.Itoa(i%20))
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
		writeIn(t, dir, "f"+strconv.Itoa(i)+".txt", strings.Repeat(line, 400))
	}
	start := func(window string) {
		t.Helper()
		if _, err := app.W.AdeTask.TaskFilesSearch(ctx, bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: window, Query: "needle"}); err != nil {
			t.Fatal(err)
		}
	}
	quiet := func(window string) {
		t.Helper()
		waitSearchDone(t, app, window)
		var total int
		for _, ev := range app.Events.Since(0, bridge.ChannelCodeSearch) {
			var p bridge.CodeSearchEvent
			if ev.Decode(t, &p); ev.Window == window && p.Error != nil {
				t.Fatalf("stop surfaced as an error: %+v", p.Error)
			}
		}
		_, _, total = taskSearchHits(t, app, window)
		time.Sleep(300 * time.Millisecond)
		if _, _, after := taskSearchHits(t, app, window); after != total {
			t.Fatalf("events kept coming after done: %d -> %d", total, after)
		}
		if total >= filesearch.MaxMatches {
			t.Fatalf("search ran to its cap (%d matches) instead of stopping", total)
		}
	}

	_, err := app.W.AdeTask.TaskFilesSearch(ctx, bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: "w0", Query: "(", Regex: true})
	if errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("bad regex = %v, want E_BAD_REQUEST", err)
	}

	start("w1")
	if err := app.W.AdeTask.TaskFilesCancelSearch(adewire.BranchArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	quiet("w1")

	start("w2")
	if err := app.W.AdeTask.TaskFilesClose(adewire.BranchArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	quiet("w2")
}

// Search reads everything on disk (node_modules, .git), skips only binary content, and a cancel
// ends the walk of a big tree early.
func TestTaskFilesSearchScope(t *testing.T) {
	f, br := doneFixture(t, "feat/api-search-scope")
	app, wt := f.app, br.Worktree
	for name, text := range map[string]string{
		"src/a.txt":              "needle\n",
		"node_modules/pkg/i.txt": "needle\n",
		"dist/out.txt":           "needle\n",
		"blob.bin":               "\x00\x01needle\n",
	} {
		if err := os.MkdirAll(filepath.Dir(filepath.Join(wt, name)), 0o755); err != nil {
			t.Fatal(err)
		}
		writeIn(t, wt, name, text)
	}
	search := func(window, query string) map[string][]int {
		t.Helper()
		args := bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: window, Query: query}
		if _, err := app.W.AdeTask.TaskFilesSearch(ctx, args); err != nil {
			t.Fatal(err)
		}
		waitSearchDone(t, app, window)
		hits, _, _ := taskSearchHits(t, app, window)
		return hits
	}
	paths := func(h map[string][]int) []string {
		out := make([]string, 0, len(h))
		for p := range h {
			out = append(out, p)
		}
		sort.Strings(out)
		return out
	}
	want := []string{"dist/out.txt", "node_modules/pkg/i.txt", "src/a.txt"}
	if got := paths(search("scope1", "needle")); !slices.Equal(got, want) {
		t.Fatalf("hits = %v, want %v (no blob.bin)", got, want)
	}
	// .git is searched too: the linked worktree's pointer file.
	if got := paths(search("scope2", "gitdir")); !slices.Equal(got, []string{".git"}) {
		t.Fatalf("hit %v, want .git", got)
	}

	for i := range 20000 {
		dir := filepath.Join(wt, "bulk", "d"+strconv.Itoa(i%100))
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
		writeIn(t, dir, "f"+strconv.Itoa(i)+".txt", "nothing here\n")
	}
	if _, err := app.W.AdeTask.TaskFilesSearch(ctx, bridge.AdeTaskFilesSearchArgs{BranchID: br.ID, WindowKey: "scope3", Query: "absent-term"}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.AdeTask.TaskFilesCancelSearch(adewire.BranchArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	waitSearchDone(t, app, "scope3")
	for _, ev := range app.Events.Since(0, bridge.ChannelCodeSearch) {
		var p bridge.CodeSearchEvent
		if ev.Decode(t, &p); ev.Window == "scope3" && p.Done {
			if p.Stats == nil || p.Stats.FilesScanned >= 20000 {
				t.Fatalf("cancelled search stats = %+v, want an early stop", p.Stats)
			}
		}
	}
}

// holdsFileSession reports whether the branch row still has a file session.
func holdsFileSession(t *testing.T, app *wireapp.App, branchID string) bool {
	t.Helper()
	state, err := app.Test.BoardState(ctx, testseam.BoardStateArgs{BranchID: branchID})
	if err != nil {
		t.Fatalf("BoardState: %v", err)
	}
	return state.FilesSession
}
