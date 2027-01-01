package configsyncflow_test

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

const (
	scenario = "config-sync"
	manifest = "version: 1\nmodules: [connections]\n"
	wait     = 10 * time.Second
)

var ctx = context.Background()

func configPath(app *wireapp.App, rel string) string {
	return filepath.Join(app.ConfigDir("connections"), rel)
}

func read(t *testing.T, path string) string {
	t.Helper()
	b, err := fileservice.Host().ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func write(t *testing.T, path, text string) {
	t.Helper()
	if err := fileservice.Host().MkdirAll(filepath.Dir(path)); err != nil {
		t.Fatal(err)
	}
	if err := fileservice.Host().WriteFile(path, []byte(text), 0o644); err != nil {
		t.Fatal(err)
	}
}

func row(t *testing.T, p configsync.Preview, id string) configsync.Row {
	t.Helper()
	for _, r := range p.Rows {
		if r.ID == id {
			return r
		}
	}
	t.Fatalf("row %s not in preview %+v", id, p.Rows)
	return configsync.Row{}
}

func setup(t *testing.T, app *wireapp.App, files map[string]string) (*rig.Repo, configsync.Status) {
	t.Helper()
	repo := app.NewRepo("shared")
	files["kira-config.yaml"] = manifest
	repo.Commit("init", files)
	svc := app.W.ConfigSyncSvc
	st, err := svc.SetRepo(bridge.ConfigSyncSetRepoArgs{URL: "file://" + repo.Dir, Branch: "main", WindowKey: "w1"})
	if err != nil {
		t.Fatalf("SetRepo: %v", err)
	}
	if _, err := svc.SetMode(bridge.ConfigSyncModeArgs{Module: "connections", Mode: "shared"}); err != nil {
		t.Fatalf("SetMode: %v", err)
	}
	return repo, st
}

func TestConfigSync(t *testing.T) {
	app := wireapp.New(t)
	svc := app.W.ConfigSyncSvc
	repo, st := setup(t, app, map[string]string{
		"connections/team.yaml":  "name: team\nhost: db.example.com\n",
		"connections/extra.yaml": "name: extra\n",
	})
	head := repo.Git("rev-parse", "HEAD")
	if !st.Configured || st.Fetched != head || st.Changes != 2 || !st.Available || !st.ShowToast {
		t.Fatalf("status after SetRepo = %+v", st)
	}
	app.Contract(t, scenario, "ConfigSyncService.Status", st,
		flowtest.Omit("url", "fetched", "fetchedAt", "appliedAt"))
	if app.Events.Since(0, bridge.ChannelConfigSyncChanged) == nil {
		t.Fatal("no configSync event")
	}

	if got, err := svc.SetFetchMinutes(bridge.ConfigSyncMinutesArgs{Minutes: 15}); err != nil || got.FetchMinutes != 15 {
		t.Fatalf("SetFetchMinutes(15) = %+v, %v", got, err)
	}
	if _, err := svc.SetFetchMinutes(bridge.ConfigSyncMinutesArgs{Minutes: 3}); err == nil {
		t.Fatal("SetFetchMinutes(3) accepted, want rejection below the 5 minute floor")
	}

	if err := svc.OpenReview(); err != nil {
		t.Fatal(err)
	}
	if err := svc.OpenReview(); err != nil {
		t.Fatal(err)
	}
	if len(app.WindowMgr.OpenedKeyed) != 1 || !strings.HasPrefix(app.WindowMgr.OpenedKeyed[0], "configsync-") {
		t.Fatalf("keyed windows = %v", app.WindowMgr.OpenedKeyed)
	}
	key := app.WindowMgr.OpenedKeyed[0]
	if app.WindowMgr.Titles[key] != "Shared config changes" || len(app.WindowMgr.Focused) != 1 {
		t.Fatalf("title %q, focused %v", app.WindowMgr.Titles[key], app.WindowMgr.Focused)
	}
	if ok, _ := svc.IsReviewWindow(bridge.ConfigSyncWindowArgs{WindowKey: key}); !ok {
		t.Fatal("review key not recognised")
	}

	pv, err := svc.Preview()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, scenario, "ConfigSyncService.Preview", pv, flowtest.Omit("token", "commit"))
	if row(t, pv, "connections/team.yaml").Kind != configsync.KindAdd || len(pv.Files) != 2 {
		t.Fatalf("preview = %+v", pv)
	}

	if _, err := svc.SetDeactivated(bridge.ConfigSyncDeactivateArgs{Module: "connections", Unit: "extra.yaml", Off: true}); err != nil {
		t.Fatal(err)
	}
	pv, err = svc.Preview()
	if err != nil {
		t.Fatal(err)
	}
	if r := row(t, pv, "connections/extra.yaml"); !r.Deactivated {
		t.Fatalf("extra row = %+v", r)
	}
	res, err := svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token})
	if err != nil {
		t.Fatalf("Apply: %v", err)
	}
	app.Contract(t, scenario, "ConfigSyncService.Apply", res, flowtest.Omit("backup"))
	if read(t, configPath(app, "team.yaml")) != "name: team\nhost: db.example.com\n" {
		t.Fatal("team.yaml not applied")
	}
	if _, err := fileservice.Host().Stat(configPath(app, "extra.yaml")); !os.IsNotExist(err) {
		t.Fatalf("deactivated unit applied: %v", err)
	}
	if st := mustStatus(t, svc); st.Applied != head || st.Changes != 0 {
		t.Fatalf("status after apply = %+v", st)
	}
	if _, err := svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token}); err == nil {
		t.Fatal("preview token reused")
	}

	// Conflict: both sides change the same file; the default keeps mine, files untouched.
	write(t, configPath(app, "team.yaml"), "name: team\nhost: mine.example.com\n")
	repo.Commit("shared host", map[string]string{"connections/team.yaml": "name: team\nhost: shared.example.com\n"})
	if _, err := svc.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	pv, err = svc.Preview()
	if err != nil {
		t.Fatal(err)
	}
	if row(t, pv, "connections/team.yaml").Kind != configsync.KindConflict {
		t.Fatalf("rows = %+v", pv.Rows)
	}
	// A second Preview and a no-change fetch keep the first token valid.
	first := pv.Token
	if pv, err = svc.Preview(); err != nil || pv.Token == first {
		t.Fatalf("second preview = %+v, %v", pv, err)
	}
	if _, err := svc.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	pv.Token = first
	res, err = svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token, Choices: map[string]string{"connections/team.yaml": configsync.ChoiceMine}})
	if err != nil || res.Kept != 1 {
		t.Fatalf("keep mine = %+v, %v", res, err)
	}
	if read(t, configPath(app, "team.yaml")) != "name: team\nhost: mine.example.com\n" {
		t.Fatal("keep mine changed the file")
	}
	// Keeping mine settles that shared change; the next one conflicts again.
	repo.Commit("shared host again", map[string]string{"connections/team.yaml": "name: team\nhost: shared2.example.com\n"})
	if _, err := svc.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	pv, err = svc.Preview()
	if err != nil {
		t.Fatal(err)
	}
	if row(t, pv, "connections/team.yaml").Kind != configsync.KindConflict {
		t.Fatalf("rows = %+v", pv.Rows)
	}
	res, err = svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token, Choices: map[string]string{"connections/team.yaml": configsync.ChoiceShared}})
	if err != nil || res.Backup == "" {
		t.Fatalf("take shared = %+v, %v", res, err)
	}
	if read(t, configPath(app, "team.yaml")) != "name: team\nhost: shared2.example.com\n" {
		t.Fatal("take shared kept the local text")
	}
	if got := read(t, filepath.Join(res.Backup, "connections", "team.yaml")); !strings.Contains(got, "mine.example.com") {
		t.Fatalf("backup holds %q", got)
	}

	repo.Commit("leak", map[string]string{"connections/leaky.yaml": "name: leaky\ntoken: sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789\n",
		"connections/plain.yaml": "name: plain\npassword: hunter2\n"})
	if _, err := svc.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	pv, err = svc.Preview()
	if err != nil {
		t.Fatal(err)
	}
	blocked := row(t, pv, "connections/leaky.yaml")
	if blocked.Kind != configsync.KindBlocked || strings.Contains(blocked.Problem, "sk-ant") {
		t.Fatalf("blocked row = %+v", blocked)
	}
	app.Contract(t, scenario, "ConfigSyncService.Preview#blocked", blocked)
	if r := row(t, pv, "connections/plain.yaml"); r.Kind != configsync.KindBlocked || strings.Contains(r.Problem, "hunter2") {
		t.Fatalf("password row = %+v", r)
	}
	if _, err := svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token}); err != nil {
		t.Fatal(err)
	}
	for _, f := range []string{"leaky.yaml", "plain.yaml"} {
		if _, err := fileservice.Host().Stat(configPath(app, f)); !os.IsNotExist(err) {
			t.Fatalf("blocked unit %s applied: %v", f, err)
		}
	}

	st = mustStatus(t, svc)
	if st, err = svc.Dismiss(bridge.ConfigSyncDismissArgs{Sha: st.Fetched}); err != nil || st.ShowToast {
		t.Fatalf("dismiss = %+v, %v", st, err)
	}
	if err := svc.CloseReview(); err != nil || len(app.WindowMgr.Closed) != 1 {
		t.Fatalf("close review: %v, closed %v", err, app.WindowMgr.Closed)
	}

	if st, err = svc.RemoveRepo(); err != nil || st.Configured {
		t.Fatalf("remove = %+v, %v", st, err)
	}
	if _, err := fileservice.Host().Stat(configPath(app, "team.yaml")); err != nil {
		t.Fatalf("applied file removed: %v", err)
	}
}

func mustStatus(t *testing.T, svc *api.ConfigSyncService) configsync.Status {
	t.Helper()
	st, err := svc.Status()
	if err != nil {
		t.Fatal(err)
	}
	return st
}

// sharedThree boots an app that shares a connections module of three files.
func sharedThree(t *testing.T) (*wireapp.App, *rig.Repo) {
	t.Helper()
	app := wireapp.New(t)
	repo, _ := setup(t, app, map[string]string{
		"connections/one.yaml":   "name: one\n",
		"connections/two.yaml":   "name: two\n",
		"connections/three.yaml": "name: three\n",
	})
	return app, repo
}

func journalPath(app *wireapp.App) string {
	return filepath.Join(app.SpaceHome, "config", ".sync", "apply.json")
}

// units lists a module folder's files but the AGENTS.md the app itself keeps there.
func units(dir string) []string {
	ents, _ := fileservice.Host().ReadDir(dir)
	var out []string
	for _, e := range ents {
		if e.Name != "AGENTS.md" {
			out = append(out, e.Name)
		}
	}
	return out
}

func preview(t *testing.T, app *wireapp.App) configsync.Preview {
	t.Helper()
	pv, err := app.W.ConfigSyncSvc.Preview()
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	return pv
}

func apply(app *wireapp.App, token string, choices map[string]string) (configsync.ApplyResult, error) {
	return app.W.ConfigSyncSvc.Apply(bridge.ConfigSyncApplyArgs{Token: token, Choices: choices})
}

func fetch(t *testing.T, app *wireapp.App) {
	t.Helper()
	if _, err := app.W.ConfigSyncSvc.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
}

// heldApply applies on the side and returns once the apply's second file write is held, with the
// path it is about to write.
func heldApply(t *testing.T, app *wireapp.App, token string, choices map[string]string) (testseam.HoldArgs, string, <-chan error) {
	t.Helper()
	hold, err := app.Test.HoldConfigSyncWrite(ctx, testseam.HoldConfigSyncWriteArgs{N: 2})
	if err != nil {
		t.Fatal(err)
	}
	done := make(chan error, 1)
	go func() {
		_, err := apply(app, token, choices)
		done <- err
	}()
	wctx, cancel := context.WithTimeout(ctx, wait)
	defer cancel()
	held, err := app.Test.WaitConfigSyncWrite(wctx, hold)
	if err != nil {
		t.Fatalf("the apply did not reach the held write: %v", err)
	}
	return hold, held.Path, done
}

// failHeldWrite puts a folder at the held write's target and lets the write run into it.
func failHeldWrite(t *testing.T, app *wireapp.App, hold testseam.HoldArgs, path string) {
	t.Helper()
	if err := fileservice.Host().MkdirAll(path); err != nil {
		t.Fatal(err)
	}
	if err := app.Test.Release(ctx, hold); err != nil {
		t.Fatal(err)
	}
}

// killHeld kills the backend in the middle of the held apply.
func killHeld(t *testing.T, app *wireapp.App, done <-chan error) {
	t.Helper()
	app.Kill(t)
	select {
	case <-done:
	case <-time.After(wait):
		t.Fatal("apply goroutine did not stop")
	}
}

func TestApplyRollsBackOnWriteFailure(t *testing.T) {
	app, _ := sharedThree(t)
	conn := app.ConfigDir("connections")
	// The "nothing left" checks here and below need a folder without units to start from.
	if ents := units(conn); len(ents) != 0 {
		t.Fatalf("connections folder holds %v before the apply", ents)
	}
	hold, path, done := heldApply(t, app, preview(t, app).Token, nil)
	failHeldWrite(t, app, hold, path)
	if err := <-done; err == nil {
		t.Fatal("apply succeeded despite a failed write")
	}
	if ents := units(conn); len(ents) != 0 {
		t.Fatalf("files left after rollback: %v", ents)
	}
	if _, err := fileservice.Host().Stat(journalPath(app)); !os.IsNotExist(err) {
		t.Fatalf("journal left: %v", err)
	}
	if st := mustStatus(t, app.W.ConfigSyncSvc); st.Applied != "" {
		t.Fatalf("applied = %q after rollback", st.Applied)
	}
}

// A crash between two writes leaves an applying journal; the next start rolls files back.
func TestRecoverRollsBackInterruptedApply(t *testing.T) {
	app, _ := sharedThree(t)
	conn, jp := app.ConfigDir("connections"), journalPath(app)
	_, _, done := heldApply(t, app, preview(t, app).Token, nil)
	journal := read(t, jp)
	killHeld(t, app, done)
	if _, err := fileservice.Host().Stat(jp); err != nil {
		t.Fatalf("no journal after the interrupted apply: %v", err)
	}
	app.Revive()
	if ents := units(conn); len(ents) != 0 {
		t.Fatalf("files left after recovery: %v", ents)
	}
	if _, err := fileservice.Host().Stat(jp); !os.IsNotExist(err) {
		t.Fatalf("journal left: %v", err)
	}
	// While a journal stays, a new preview is refused and the status says why.
	write(t, jp, journal)
	if _, err := app.W.ConfigSyncSvc.Preview(); err == nil {
		t.Fatal("preview accepted over an unsettled journal")
	}
	if st := mustStatus(t, app.W.ConfigSyncSvc); st.Problem == nil || st.Problem.Kind != configsync.ProblemInterrupted {
		t.Fatalf("status problem = %+v", st.Problem)
	}
	app.Restart()
	if _, err := fileservice.Host().Stat(jp); !os.IsNotExist(err) {
		t.Fatalf("Recover: %v", err)
	}
	app.Restart()
	if _, err := fileservice.Host().Stat(jp); !os.IsNotExist(err) {
		t.Fatalf("second Recover: %v", err)
	}
}

// Two applies in one second keep both backups, each with its own bytes.
func TestSameSecondBackupsStayDistinct(t *testing.T) {
	app, repo := sharedThree(t)
	if _, err := apply(app, preview(t, app).Token, nil); err != nil {
		t.Fatal(err)
	}
	conn := app.ConfigDir("connections")
	one, two := filepath.Join(conn, "one.yaml"), filepath.Join(conn, "two.yaml")
	stamp := func(dir string) string { return filepath.Base(dir)[:len("configsync-20060102T150405Z")] }
	// The backend keeps real time, so a round whose applies straddle a second proves nothing.
	for round := 1; ; round++ {
		local1, shared2 := fmt.Sprintf("name: one\nlocal: %d\n", round), fmt.Sprintf("name: one\nshared: %d\n", round)
		local3, shared4 := fmt.Sprintf("name: two\nlocal: %d\n", round), fmt.Sprintf("name: two\nshared: %d\n", round)
		time.Sleep(time.Until(time.Now().Truncate(time.Second).Add(time.Second)))

		write(t, one, local1)
		repo.Commit("edit", map[string]string{"connections/one.yaml": shared2})
		fetch(t, app)
		pv := preview(t, app)
		r := row(t, pv, "connections/one.yaml")
		res, err := apply(app, pv.Token, map[string]string{r.ID: "shared"})
		if err != nil {
			t.Fatalf("second apply: %v", err)
		}
		if read(t, one) != shared2 {
			t.Fatalf("one.yaml = %q", read(t, one))
		}
		// The second apply backs up the local edit under a fresh dir.
		if got := read(t, filepath.Join(res.Backup, "connections", "one.yaml")); got != local1 {
			t.Fatalf("backup = %q", got)
		}
		write(t, two, local3)
		repo.Commit("edit2", map[string]string{"connections/two.yaml": shared4})
		fetch(t, app)
		pv = preview(t, app)
		r = row(t, pv, "connections/two.yaml")
		res2, err := apply(app, pv.Token, map[string]string{r.ID: "shared"})
		if err != nil {
			t.Fatal(err)
		}
		if res2.Backup == res.Backup {
			t.Fatalf("both applies share backup dir %s", res.Backup)
		}
		if got := read(t, filepath.Join(res.Backup, "connections", "one.yaml")); got != local1 {
			t.Fatalf("first backup overwritten: %q", got)
		}
		if got := read(t, filepath.Join(res2.Backup, "connections", "two.yaml")); got != local3 {
			t.Fatalf("second backup = %q", got)
		}
		if stamp(res.Backup) == stamp(res2.Backup) {
			t.Logf("same second in round %d", round)
			return
		}
		if round == 10 {
			t.Fatal("no two applies fell in one second in 10 rounds")
		}
	}
}

// A write failing after earlier files landed restores them byte for byte.
func TestMidApplyFailureRestoresReplacedFiles(t *testing.T) {
	app, repo := sharedThree(t)
	conn := app.ConfigDir("connections")
	write(t, filepath.Join(conn, "one.yaml"), "name: one\nmine: 1\n")
	write(t, filepath.Join(conn, "two.yaml"), "name: two\nmine: 2\n")
	repo.Commit("edit", map[string]string{
		"connections/one.yaml": "name: one\nshared: 1\n",
		"connections/two.yaml": "name: two\nshared: 2\n",
	})
	fetch(t, app)
	pv := preview(t, app)
	choices := map[string]string{}
	for _, id := range []string{"connections/one.yaml", "connections/two.yaml"} {
		choices[row(t, pv, id).ID] = "shared"
	}
	hold, path, done := heldApply(t, app, pv.Token, choices)
	failHeldWrite(t, app, hold, path)
	if err := <-done; err == nil {
		t.Fatal("apply succeeded despite failing write")
	}
	for name, want := range map[string]string{"one.yaml": "name: one\nmine: 1\n", "two.yaml": "name: two\nmine: 2\n"} {
		fi, err := fileservice.Host().Stat(filepath.Join(conn, name))
		if err != nil || fi.Dir {
			_ = fileservice.Host().RemoveAll(filepath.Join(conn, name))
			continue
		}
		if got := read(t, filepath.Join(conn, name)); got != want {
			t.Fatalf("%s = %q, want %q", name, got, want)
		}
	}
	if _, err := fileservice.Host().Stat(journalPath(app)); !os.IsNotExist(err) {
		t.Fatalf("journal left: %v", err)
	}
	if st := mustStatus(t, app.W.ConfigSyncSvc); st.Problem != nil && st.Problem.Kind == configsync.ProblemInterrupted {
		t.Fatalf("status shows interrupted: %+v", st.Problem)
	}
}

func TestRecoverFinishesCommittedJournal(t *testing.T) {
	app, _ := sharedThree(t)
	conn, jp := app.ConfigDir("connections"), journalPath(app)
	_, _, done := heldApply(t, app, preview(t, app).Token, nil)
	killHeld(t, app, done)
	b, err := fileservice.Host().ReadFile(jp)
	if err != nil {
		t.Fatal(err)
	}
	// Finish the writes by hand, then mark the journal committed as the crashed apply would.
	for name, text := range map[string]string{"one.yaml": "name: one\n", "two.yaml": "name: two\n", "three.yaml": "name: three\n"} {
		write(t, filepath.Join(conn, name), text)
	}
	committed := strings.Replace(string(b), `"state": "applying"`, `"state": "committed"`, 1)
	if committed == string(b) {
		committed = strings.Replace(string(b), `"state":"applying"`, `"state":"committed"`, 1)
	}
	if committed == string(b) {
		t.Fatalf("journal state not found in %s", b)
	}
	write(t, jp, committed)
	app.Revive()
	if st := mustStatus(t, app.W.ConfigSyncSvc); st.Problem != nil && st.Problem.Kind == configsync.ProblemInterrupted {
		t.Fatalf("Recover: %+v", st.Problem)
	}
	for _, name := range []string{"one.yaml", "two.yaml", "three.yaml"} {
		if _, err := fileservice.Host().Stat(filepath.Join(conn, name)); err != nil {
			t.Fatalf("%s missing after recovery: %v", name, err)
		}
	}
	if _, err := fileservice.Host().Stat(jp); !os.IsNotExist(err) {
		t.Fatalf("journal left: %v", err)
	}
	if _, err := fileservice.Host().Stat(filepath.Join(app.SpaceHome, "config", ".sync", "base.next")); !os.IsNotExist(err) {
		t.Fatalf("base.next left: %v", err)
	}
}

// An edit to a target after the preview fails the apply and writes nothing.
func TestStalePreviewWritesNothing(t *testing.T) {
	app, repo := sharedThree(t)
	pv := preview(t, app)
	conn := app.ConfigDir("connections")
	write(t, filepath.Join(conn, "one.yaml"), "name: edited\n")
	if _, err := apply(app, pv.Token, nil); err == nil {
		t.Fatal("apply accepted after a target changed")
	}
	if _, err := fileservice.Host().Stat(filepath.Join(conn, "two.yaml")); !os.IsNotExist(err) {
		t.Fatalf("two.yaml written by a stale apply: %v", err)
	}
	if got := read(t, filepath.Join(conn, "one.yaml")); got != "name: edited\n" {
		t.Fatalf("one.yaml = %q", got)
	}
	pv = preview(t, app)
	repo.Commit("more", map[string]string{"connections/four.yaml": "name: four\n"})
	fetch(t, app)
	if _, err := apply(app, pv.Token, nil); err == nil {
		t.Fatal("apply accepted after a newer fetch")
	}
	if _, err := fileservice.Host().Stat(filepath.Join(conn, "four.yaml")); !os.IsNotExist(err) {
		t.Fatalf("four.yaml written: %v", err)
	}
}

// A shared agent settings file keeps ${NAME} and ${secret:NAME} as text; the preview flags a secret
// with no local value.
func TestAgentSettingsReferencesStayText(t *testing.T) {
	app := wireapp.New(t)
	repo := app.NewRepo("shared-agent")
	const settings = "env:\n  PLAIN: ${HOME}\n  TOKEN: ${secret:team-token}\n  OTHER: ${secret:have-it}\n"
	repo.Commit("init", map[string]string{"kira-config.yaml": "version: 1\nmodules: [agent]\n", "agent/settings.yaml": settings})
	svc := app.W.ConfigSyncSvc
	if _, err := svc.SetRepo(bridge.ConfigSyncSetRepoArgs{URL: "file://" + repo.Dir, Branch: "main", WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.SetMode(bridge.ConfigSyncModeArgs{Module: "agent", Mode: "shared"}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AgentSettingsSvc.SetSecret(agentcfg.SetSecretArgs{Name: "have-it", Value: "MARK-local-secret-value"}); err != nil {
		t.Fatal(err)
	}
	pv, err := svc.Preview()
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	app.Contract(t, "config-sync-agent", "ConfigSyncService.Preview#agent", pv, flowtest.Mask("token", "commit"))
	r := row(t, pv, "agent/settings.yaml")
	if len(r.UnsetSecrets) != 1 || r.UnsetSecrets[0] != "team-token" {
		t.Fatalf("UnsetSecrets = %v, want only team-token", r.UnsetSecrets)
	}
	if _, err := svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token}); err != nil {
		t.Fatalf("Apply: %v", err)
	}
	got := read(t, filepath.Join(app.ConfigDir("agent"), "settings.yaml"))
	if got != settings {
		t.Fatalf("applied settings = %q, want the shared text with references intact", got)
	}
	if strings.Contains(got, "MARK-local-secret-value") {
		t.Fatal("applied file holds a secret value")
	}
}

// Environments sync as their own module; an environment file still shared under api/ is shown
// blocked and never written, since environments left the api folder.
func TestEnvironmentsModuleAndMovedFile(t *testing.T) {
	app := wireapp.New(t)
	repo := app.NewRepo("shared-env")
	repo.Commit("init", map[string]string{
		"kira-config.yaml":                   "version: 1\nmodules: [api, environments]\n",
		"environments/prod.environment.yaml": "name: Prod\nvariables:\n  - name: token\n    secret: ${secret:prod.token}\n",
		"api/old.environment.yaml":           "name: Old\n",
	})
	svc := app.W.ConfigSyncSvc
	if _, err := svc.SetRepo(bridge.ConfigSyncSetRepoArgs{URL: "file://" + repo.Dir, Branch: "main", WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	for _, m := range []string{"api", "environments"} {
		if _, err := svc.SetMode(bridge.ConfigSyncModeArgs{Module: m, Mode: "shared"}); err != nil {
			t.Fatal(err)
		}
	}
	pv, err := svc.Preview()
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	if r := row(t, pv, "environments/prod.environment.yaml"); r.Kind == configsync.KindBlocked {
		t.Errorf("environments row blocked: %+v", r)
	}
	if r := row(t, pv, "api/old.environment.yaml"); r.Kind != configsync.KindBlocked || r.Problem == "" {
		t.Errorf("api environment row = %+v, want blocked with a problem", r)
	}
	if _, err := svc.Apply(bridge.ConfigSyncApplyArgs{Token: pv.Token}); err != nil {
		t.Fatalf("Apply: %v", err)
	}
	if got := read(t, filepath.Join(app.ConfigDir("environments"), "prod.environment.yaml")); !strings.Contains(got, "${secret:prod.token}") {
		t.Errorf("applied environment = %q, want the shared text", got)
	}
	if _, err := os.Stat(filepath.Join(app.ConfigDir("api"), "old.environment.yaml")); err == nil {
		t.Error("a blocked api environment file was written")
	}
}
