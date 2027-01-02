package upgradeflow_test

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// `kira-headless upgrade --home` upgrades a home without starting a backend. An absolute path in
// KIRA_TEST_BACKEND names the program to test in place of a build.

func upgrader(t *testing.T) string {
	t.Helper()
	if v := os.Getenv(wireapp.EnvBackend); filepath.IsAbs(v) {
		return v
	}
	return rig.Headless.Path(t)
}

// unpacked is the home of tag in a folder of its own.
func unpacked(t *testing.T, tag string) *oldhome.Home {
	t.Helper()
	root := t.TempDir()
	dirs := oldhome.Dirs{
		Root: root, Space: filepath.Join(root, "space"), User: filepath.Join(root, "user"),
		Work: filepath.Join(root, "work"),
	}
	return oldhome.Unpack(t, tag, dirs)
}

// upgradeCommand is `upgrade --home home`, killing itself after stopAfter when that is set.
func upgradeCommand(t *testing.T, program, home, stopAfter string, shell ...string) *exec.Cmd {
	t.Helper()
	args := append(slices.Clone(shell), program, "upgrade", "--home", home)
	cmd := exec.Command(args[0], args[1:]...)
	cmd.Env = os.Environ()
	cmd.Env = slices.DeleteFunc(cmd.Env, func(e string) bool { return strings.HasPrefix(e, wireapp.EnvOptions+"=") })
	if stopAfter != "" {
		doc, err := json.Marshal(testopts.Document{Version: testopts.Version, Upgrade: testopts.Upgrade{StopAfter: stopAfter}})
		if err != nil {
			t.Fatal(err)
		}
		path := filepath.Join(t.TempDir(), "options.json")
		if err := os.WriteFile(path, doc, 0o600); err != nil {
			t.Fatal(err)
		}
		cmd.Env = append(cmd.Env, wireapp.EnvOptions+"="+path)
	}
	return cmd
}

type ran struct {
	code   int // -1 when a signal ended it
	stderr string
}

func runUpgrade(t *testing.T, cmd *exec.Cmd) ran {
	t.Helper()
	var stderr strings.Builder
	cmd.Stderr = &stderr
	err := cmd.Run()
	var exit *exec.ExitError
	if err != nil && !errors.As(err, &exit) {
		t.Fatal(err)
	}
	return ran{code: cmd.ProcessState.ExitCode(), stderr: stderr.String()}
}

func upgradeAlone(t *testing.T, program, home string) {
	t.Helper()
	if r := runUpgrade(t, upgradeCommand(t, program, home, "")); r.code != 0 {
		t.Fatalf("exit %d: %s", r.code, r.stderr)
	}
}

// backups are the folders below home/backups.
func backups(t *testing.T, home string) []string {
	t.Helper()
	entries, err := os.ReadDir(filepath.Join(home, "backups"))
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	for _, e := range entries {
		out = append(out, e.Name())
	}
	return out
}

// sameRows fails unless b holds the databases a held: the versions and every row.
func sameRows(t *testing.T, a, b *oldhome.State) {
	t.Helper()
	if !reflect.DeepEqual(a.Versions, b.Versions) {
		t.Errorf("versions %v, want %v", b.Versions, a.Versions)
	}
	if !reflect.DeepEqual(a.Tables, b.Tables) {
		t.Errorf("rows differ")
	}
}

func pending(s *oldhome.State) bool {
	for db, newest := range oldhome.Latest() {
		if v, ok := s.Versions[db]; ok && v < newest {
			return true
		}
	}
	return false
}

// checkBackup wants one closed copy holding before, private to the user.
func checkBackup(t *testing.T, home string, before *oldhome.State) {
	t.Helper()
	made := backups(t, home)
	if !pending(before) {
		if len(made) != 0 {
			t.Errorf("nothing was pending, made %v", made)
		}
		return
	}
	if len(made) != 1 || !strings.HasPrefix(made[0], strconv.Itoa(before.Versions["kira.db"])+"-") {
		t.Fatalf("backups %v, want one of version %d", made, before.Versions["kira.db"])
	}
	dir := filepath.Join(home, "backups", made[0])
	copied := read(t, dir)
	sameRows(t, before, copied)
	if _, err := os.Stat(filepath.Join(dir, "backup.json")); err != nil {
		t.Error(err)
	}
	checkMode(t, filepath.Dir(dir), 0o700)
	checkMode(t, dir, 0o700)
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range entries {
		checkMode(t, filepath.Join(dir, e.Name()), 0o600)
	}
}

func checkMode(t *testing.T, path string, want fs.FileMode) {
	t.Helper()
	info, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if got := info.Mode().Perm(); got != want {
		t.Errorf("%s has mode %o, want %o", path, got, want)
	}
}

// checkDataFile wants data.db private to the user and nothing left of the file it was made in.
func checkDataFile(t *testing.T, home string) {
	t.Helper()
	checkMode(t, filepath.Join(home, "data.db"), 0o600)
	left, err := filepath.Glob(filepath.Join(home, "data.db.new*"))
	if err != nil || len(left) != 0 {
		t.Errorf("left %v, %v", left, err)
	}
}

func TestCommandUpgradesEveryHome(t *testing.T) {
	program := upgrader(t)
	for _, tag := range oldhome.Tags {
		t.Run(tag, func(t *testing.T) {
			home := unpacked(t, tag).Space
			before := read(t, home)
			upgradeAlone(t, program, home)
			after := read(t, home)
			check(t, oldhome.Upgraded(before, after))
			checkBackup(t, home, before)
			checkMode(t, home, 0o700)
			checkMode(t, filepath.Join(home, "kira.db"), 0o600)
			checkDataFile(t, home)

			made := backups(t, home)
			upgradeAlone(t, program, home)
			sameRows(t, after, read(t, home))
			if again := backups(t, home); !slices.Equal(again, made) {
				t.Errorf("a second run changed the backups: %v, then %v", made, again)
			}
		})
	}
}

// finished runs the upgrade again on a home one was cut short on, and wants the whole result.
func finished(t *testing.T, program, home string, before *oldhome.State) {
	t.Helper()
	upgradeAlone(t, program, home)
	check(t, oldhome.Upgraded(before, read(t, home)))
	checkBackup(t, home, before)
	checkDataFile(t, home)
}

func TestCommandKilledAfterEachPoint(t *testing.T) {
	program := upgrader(t)
	h := unpacked(t, "v0.3.40")
	before := read(t, h.Space)
	var points []string
	for _, step := range oldhome.SQLSteps {
		if step.Version > before.Versions[step.DB] {
			points = append(points, step.ID)
		}
	}
	// copy and compare are the move's points before step 156.
	for _, point := range append(points, "copy", "compare", "backup-copied", "backup", "closed") {
		t.Run(point, func(t *testing.T) {
			h.Snapshot.Restore(t, h.Space)
			cmd := upgradeCommand(t, program, h.Space, point)
			r := runUpgrade(t, cmd)
			status, ok := cmd.ProcessState.Sys().(syscall.WaitStatus)
			if !ok || status.Signal() != syscall.SIGKILL {
				t.Fatalf("not killed, exit %d: %s", r.code, r.stderr)
			}
			finished(t, program, h.Space, before)
		})
	}
}

func TestCommandKilled(t *testing.T) {
	program := upgrader(t)
	for _, tag := range []string{"v0.3.40", "v0.4.6"} {
		t.Run(tag, func(t *testing.T) {
			h := unpacked(t, tag)
			before := read(t, h.Space)
			began := time.Now()
			upgradeAlone(t, program, h.Space)
			took := time.Since(began)

			early := 0
			for i := 1; i <= kills; i++ {
				after := took * time.Duration(i) / (kills + 1)
				h.Snapshot.Restore(t, h.Space)
				cmd := upgradeCommand(t, program, h.Space, "")
				if err := cmd.Start(); err != nil {
					t.Fatal(err)
				}
				time.Sleep(after)
				_ = cmd.Process.Kill()
				_ = cmd.Wait()
				left := read(t, h.Space).Versions["kira.db"]
				if left < oldhome.Latest()["kira.db"] {
					early++
				}
				t.Logf("kill after %v of %v: version %d", after.Round(time.Millisecond), took.Round(time.Millisecond), left)
				finished(t, program, h.Space, before)
				if t.Failed() {
					return
				}
			}
			if early == 0 {
				t.Errorf("no kill of %d fell before the last step", kills)
			}
		})
	}
}

// underLimit runs the upgrade where no file can grow past blocks of 512 bytes, which stands in
// for a full disk. The signal is ignored, so the write fails as it does there.
func underLimit(t *testing.T, program, home string, blocks int) ran {
	t.Helper()
	script := `trap "" XFSZ; ulimit -f ` + strconv.Itoa(blocks) + `; exec "$0" "$@"`
	r := runUpgrade(t, upgradeCommand(t, program, home, "", "sh", "-c", script))
	if r.code != 0 && r.code != 1 {
		t.Fatalf("under %d blocks: exit %d: %s", blocks, r.code, r.stderr)
	}
	return r
}

func TestCommandOnAFullDisk(t *testing.T) {
	program := upgrader(t)
	h := unpacked(t, "v0.3.40")
	before := read(t, h.Space)

	t.Run("at the copy", func(t *testing.T) {
		failed := 0
		for blocks := 64; ; blocks += blocks / 4 {
			h.Snapshot.Restore(t, h.Space)
			r := underLimit(t, program, h.Space, blocks)
			if r.code == 0 {
				break
			}
			if strings.Contains(r.stderr, "back up before the upgrade") {
				failed++
				if made := backups(t, h.Space); slices.Contains(made, "new") || slices.Contains(made, "open") {
					t.Errorf("under %d blocks: the copy failed and left %v", blocks, made)
				}
				sameRows(t, before, read(t, h.Space))
			}
			finished(t, program, h.Space, before)
			if t.Failed() {
				t.Fatalf("under %d blocks: %s", blocks, r.stderr)
			}
		}
		if failed == 0 {
			t.Error("no limit stopped the copy")
		}
	})

	// The steps write less than the copy holds, so the disk fills after a first run left the copy.
	t.Run("at a step", func(t *testing.T) {
		h.Snapshot.Restore(t, h.Space)
		runUpgrade(t, upgradeCommand(t, program, h.Space, "141"))
		if r := underLimit(t, program, h.Space, 16); r.code != 1 {
			t.Fatalf("no step failed: %s", r.stderr)
		}
		finished(t, program, h.Space, before)
	})

	// Step 155 leaves the move's own file as the next one to be written.
	t.Run("at the move", func(t *testing.T) {
		h.Snapshot.Restore(t, h.Space)
		runUpgrade(t, upgradeCommand(t, program, h.Space, "155"))
		stopped := read(t, h.Space)
		if r := underLimit(t, program, h.Space, 16); r.code != 1 {
			t.Fatalf("the move did not fail: %s", r.stderr)
		}
		sameRows(t, stopped, read(t, h.Space))
		for _, name := range []string{"data.db", "data.db.new"} {
			if _, err := os.Stat(filepath.Join(h.Space, name)); !errors.Is(err, fs.ErrNotExist) {
				t.Errorf("%s after a failed move: %v", name, err)
			}
		}
		finished(t, program, h.Space, before)
	})
}

// A user who puts a backup back by hand may leave data.db behind, changed since the upgrade: the
// next upgrade takes the rows of the backup and keeps the other file aside.
func TestCommandAfterABackupRestoredByHand(t *testing.T) {
	program := upgrader(t)
	home := unpacked(t, "v0.4.9").Space
	before := read(t, home)
	upgradeAlone(t, program, home)
	made := backups(t, home)
	if len(made) != 1 {
		t.Fatalf("backups %v", made)
	}
	changeFile(t, home, "data.db", `UPDATE connections SET name = name || ' since'`)
	since := read(t, home).Tables["connections"]

	for _, name := range []string{"kira.db", "review.db"} {
		for _, suffix := range []string{"", "-wal", "-shm"} {
			if err := os.Remove(filepath.Join(home, name+suffix)); err != nil && !errors.Is(err, fs.ErrNotExist) {
				t.Fatal(err)
			}
		}
		b, err := os.ReadFile(filepath.Join(home, "backups", made[0], name))
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(home, name), b, 0o600); err != nil {
			t.Fatal(err)
		}
	}

	upgradeAlone(t, program, home)
	check(t, oldhome.Upgraded(before, read(t, home)))
	checkDataFile(t, home)
	aside, err := filepath.Glob(filepath.Join(home, "backups", "data-*"))
	if err != nil || len(aside) != 1 {
		t.Fatalf("set aside %v, %v", aside, err)
	}
	kept := read(t, aside[0]).Tables["connections"]
	if kept == nil || !reflect.DeepEqual(kept.Rows, since.Rows) {
		t.Error("the file set aside lost the rows changed since the upgrade")
	}
}

// Once the rows are data.db's, an upgrade with work to do copies that file too. An older review.db
// put back by hand gives it work.
func TestCommandBacksUpTheDataFile(t *testing.T) {
	program := upgrader(t)
	var home string
	for _, tag := range oldhome.Tags {
		space := unpacked(t, tag).Space
		if v, ok := read(t, space).Versions["review.db"]; ok && v < oldhome.Latest()["review.db"] {
			home = space
			break
		}
	}
	if home == "" {
		t.Fatal("no old home has a step of review.db to run")
	}
	upgradeAlone(t, program, home)
	first := backups(t, home)
	if len(first) != 1 {
		t.Fatalf("backups %v", first)
	}
	for _, suffix := range []string{"", "-wal", "-shm"} {
		if err := os.Remove(filepath.Join(home, "review.db"+suffix)); err != nil && !errors.Is(err, fs.ErrNotExist) {
			t.Fatal(err)
		}
	}
	b, err := os.ReadFile(filepath.Join(home, "backups", first[0], "review.db"))
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(home, "review.db"), b, 0o600); err != nil {
		t.Fatal(err)
	}
	stopped := read(t, home)

	upgradeAlone(t, program, home)
	made := slices.DeleteFunc(backups(t, home), func(name string) bool { return name == first[0] })
	if len(made) != 1 {
		t.Fatalf("new backups %v", made)
	}
	dir := filepath.Join(home, "backups", made[0])
	checkMode(t, filepath.Join(dir, "data.db"), 0o600)
	copied := read(t, dir)
	if copied.Versions["data.db"] != stopped.Versions["data.db"] || copied.Tables["connections"] == nil {
		t.Errorf("the backup holds versions %v", copied.Versions)
	}
	sameRows(t, stopped, copied)
}

func setVersion(t *testing.T, home string, version int) {
	t.Helper()
	change(t, home, `UPDATE schema_version SET version = `+strconv.Itoa(version))
}

func change(t *testing.T, home string, statements ...string) {
	t.Helper()
	changeFile(t, home, "kira.db", statements...)
}

func changeFile(t *testing.T, home, file string, statements ...string) {
	t.Helper()
	db, err := sqlitex.Open(filepath.Join(home, file))
	if err != nil {
		t.Fatal(err)
	}
	defer func() {
		if err := db.Close(); err != nil {
			t.Fatal(err)
		}
	}()
	for _, s := range statements {
		if _, err := db.Exec(s); err != nil {
			t.Fatal(err)
		}
	}
}

// refused wants exit 1 saying each of texts, with no copy made and no row changed.
func refused(t *testing.T, program, home string, texts ...string) {
	t.Helper()
	before := read(t, home)
	r := runUpgrade(t, upgradeCommand(t, program, home, ""))
	if r.code != 1 {
		t.Errorf("exit %d, want 1: %s", r.code, r.stderr)
	}
	for _, want := range texts {
		if !strings.Contains(r.stderr, want) {
			t.Errorf("stderr does not say %q: %s", want, r.stderr)
		}
	}
	if made := backups(t, home); len(made) != 0 {
		t.Errorf("made backups %v", made)
	}
	sameRows(t, before, read(t, home))
}

func TestCommandRefused(t *testing.T) {
	program := upgrader(t)
	for _, version := range []int{999, 139} {
		t.Run(strconv.Itoa(version), func(t *testing.T) {
			home := unpacked(t, "v0.3.40").Space
			setVersion(t, home, version)
			refused(t, program, home, "schema_version ("+strconv.Itoa(version)+")")
		})
	}
	t.Run("held", func(t *testing.T) {
		home := unpacked(t, "v0.3.40").Space
		lock, ok, err := filelock.TryLock(filepath.Join(home, "app.lock"))
		if err != nil || !ok {
			t.Fatal(ok, err)
		}
		defer func() { _ = lock.Close() }()
		refused(t, program, home, "another instance")
	})
}

// The old app may have run between a copy and the first step: the copy is made again.
func TestCommandCopiesAgainAnUnstartedUpgrade(t *testing.T) {
	program := upgrader(t)
	home := unpacked(t, "v0.3.40").Space
	runUpgrade(t, upgradeCommand(t, program, home, "backup"))
	if made := backups(t, home); !slices.Equal(made, []string{"open"}) {
		t.Fatalf("backups %v, want open", made)
	}
	change(t, home, `CREATE TABLE since_the_copy (id INTEGER PRIMARY KEY) STRICT`, `INSERT INTO since_the_copy VALUES (1)`)
	before := read(t, home)
	finished(t, program, home, before)
}
