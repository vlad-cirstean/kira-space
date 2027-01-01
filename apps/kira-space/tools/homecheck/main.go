// Command homecheck counts the rows of a copy of a Kira Space home before and after the upgrade:
//
//	bun run home:check [--details <file>] [--backend <program>] <folder>
//
// With --backend, `<program> upgrade --home <copy>` upgrades in place of the Go steps.
//
// It upgrades a private copy of the databases and config files and never starts the app, so nothing
// follows the paths in the data. It prints table names and counts only, so the output is safe to
// send. It exits 1 when a row is unexplained.
package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"log/slog"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"text/tabwriter"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	reviewsteps "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/kirapaths"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

func main() {
	slog.SetDefault(slog.New(slog.DiscardHandler))
	os.Exit(run(os.Args[1:], os.Stdout, os.Stderr))
}

func run(args []string, stdout, stderr io.Writer) int {
	flags := flag.NewFlagSet("homecheck", flag.ContinueOnError)
	flags.SetOutput(stderr)
	details := flags.String("details", "", "write table, column and salted key hash of each unexplained row to this file")
	backend := flags.String("backend", "", "upgrade with this program in place of the Go steps")
	if err := flags.Parse(args); err != nil {
		return 2
	}
	if flags.NArg() != 1 {
		fmt.Fprintln(stderr, "usage: homecheck [--details <file>] [--backend <program>] <folder>")
		return 2
	}
	by := upgrade
	if *backend != "" {
		by = upgradeBy(*backend)
	}
	unexplained, err := check(flags.Arg(0), *details, by, stdout)
	switch {
	case err != nil:
		fmt.Fprintln(stderr, "homecheck:", err)
		return 2
	case unexplained > 0:
		return 1
	}
	return 0
}

var errLive = errors.New("that is the live home: quit Kira Space, copy the folder and check the copy")

// refuse rejects the live home, a folder inside it and a folder a running app holds.
func refuse(folder string) error {
	given, err := filepath.EvalSymlinks(folder)
	if err != nil {
		return errors.New("the folder cannot be opened")
	}
	if given, err = filepath.Abs(given); err != nil {
		return err
	}
	lives := []string{kirapaths.SpaceHome()}
	if user, err := os.UserHomeDir(); err == nil {
		lives = append(lives, filepath.Join(user, ".kira-space"))
	}
	for _, live := range lives {
		info, err := os.Stat(live)
		if err != nil {
			continue
		}
		// SameFile per parent also catches another spelling on a case-blind disk.
		for dir := given; ; dir = filepath.Dir(dir) {
			if at, err := os.Stat(dir); err == nil && os.SameFile(at, info) {
				return errLive
			}
			if dir == filepath.Dir(dir) {
				break
			}
		}
	}
	held, err := filelock.Held(filepath.Join(given, "app.lock"))
	if err != nil {
		return errors.New("app.lock cannot be read")
	}
	if held {
		return errors.New("a running Kira Space holds this folder")
	}
	if _, err := os.Stat(filepath.Join(given, "kira.db")); err != nil {
		return errors.New("the folder has no kira.db")
	}
	return nil
}

// copyHome copies what the upgrade reads, and nothing else.
func copyHome(from, to string) error {
	for _, db := range oldhome.Databases {
		for _, name := range []string{db, db + "-wal"} {
			err := copyFile(filepath.Join(from, name), filepath.Join(to, name))
			if err != nil && !errors.Is(err, fs.ErrNotExist) {
				return err
			}
		}
	}
	config := filepath.Join(from, "config")
	if resolved, err := filepath.EvalSymlinks(config); err == nil {
		config = resolved
	}
	return filepath.WalkDir(config, func(p string, d fs.DirEntry, err error) error {
		if errors.Is(err, fs.ErrNotExist) {
			return nil
		}
		if err != nil {
			return err
		}
		rel, err := filepath.Rel(config, p)
		if err != nil {
			return err
		}
		target := filepath.Join(to, "config", rel)
		switch {
		case d.IsDir():
			return os.MkdirAll(target, 0o700)
		case d.Type().IsRegular():
			return copyFile(p, target)
		}
		return nil
	})
}

func copyFile(from, to string) (err error) {
	in, err := os.Open(from)
	if err != nil {
		return err
	}
	defer func() { _ = in.Close() }()
	out, err := os.OpenFile(to, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, out.Close()) }()
	_, err = io.Copy(out, in)
	return err
}

// upgrade runs the schema steps of both databases, as the app does when it opens them.
func upgrade(home string) error {
	db, err := storage.OpenAt(home)
	if err != nil {
		return err
	}
	if err := db.Close(); err != nil {
		return err
	}
	review := filepath.Join(home, "review.db")
	if _, err := os.Stat(review); errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	steps, err := reviewsteps.All()
	if err != nil {
		return err
	}
	sqlDB, err := sqlitex.Open(review)
	if err != nil {
		return err
	}
	return errors.Join(sqlitex.Migrate(sqlDB, steps), sqlDB.Close())
}

// upgradeBy runs a backend's own upgrade command.
func upgradeBy(program string) func(string) error {
	return func(home string) error {
		var out bytes.Buffer
		exit, err := procgroup.RunSession(context.Background(), []string{program, "upgrade", "--home", home},
			procgroup.Opts{Timeout: 30 * time.Minute, Stdout: &out, Stderr: &out})
		if err == nil && (exit.Code != 0 || exit.TimedOut) {
			err = fmt.Errorf("%s upgrade: exit %d", filepath.Base(program), exit.Code)
		}
		if err != nil {
			return fmt.Errorf("%w: %s", err, strings.TrimSpace(out.String()))
		}
		return nil
	}
}

// check returns the number of unexplained differences.
func check(folder, details string, upgrade func(string) error, stdout io.Writer) (n int, err error) {
	if err := refuse(folder); err != nil {
		return 0, err
	}
	temp, err := os.MkdirTemp("", "homecheck-*")
	if err != nil {
		return 0, err
	}
	defer func() { err = errors.Join(err, os.RemoveAll(temp)) }()
	// An error may quote a path.
	defer func() {
		if err != nil {
			err = errors.New(strings.NewReplacer(temp, "<copy>", folder, "<folder>").Replace(err.Error()))
		}
	}()

	if err := copyHome(folder, temp); err != nil {
		return 0, fmt.Errorf("copy: %w", err)
	}
	before, err := oldhome.Read(temp)
	if err != nil {
		return 0, fmt.Errorf("read before the upgrade: %w", err)
	}
	if err := upgrade(temp); err != nil {
		return 0, fmt.Errorf("upgrade: %w", err)
	}
	after, err := oldhome.Read(temp)
	if err != nil {
		return 0, fmt.Errorf("read after the upgrade: %w", err)
	}
	report := oldhome.Upgraded(before, after)
	print(stdout, before, after, report)
	if details != "" && len(report.Differences) > 0 {
		if err := writeDetails(details, report); err != nil {
			return 0, fmt.Errorf("details: %w", err)
		}
	}
	return len(report.Differences), nil
}

func print(w io.Writer, before, after *oldhome.State, report oldhome.Report) {
	for _, db := range slices.Sorted(maps.Keys(before.Versions)) {
		fmt.Fprintf(w, "%s: version %d -> %d\n", db, before.Versions[db], after.Versions[db])
	}

	// A difference of a file names its path where a table's name goes, so files are counted apart.
	unexplained := map[string]map[string]bool{}
	files := 0
	for _, d := range report.Differences {
		if strings.HasSuffix(d.What, "file") {
			files++
			continue
		}
		if unexplained[d.Table] == nil {
			unexplained[d.Table] = map[string]bool{}
		}
		unexplained[d.Table][d.Key] = true
	}
	steps := oldhome.Tally(before, after.Versions)
	tables := map[string]bool{}
	for _, s := range []*oldhome.State{before, after} {
		for name := range s.Tables {
			tables[name] = true
		}
	}
	for name := range unexplained {
		tables[name] = true
	}
	rows := func(s *oldhome.State, table string) int {
		if t := s.Tables[table]; t != nil {
			return len(t.Rows)
		}
		return 0
	}
	out := tabwriter.NewWriter(w, 0, 0, 2, ' ', 0)
	fmt.Fprintln(out, "table\tbefore\tafter\tunexplained\tchanged by step")
	for _, name := range slices.Sorted(maps.Keys(tables)) {
		var by []string
		for _, step := range oldhome.SQLSteps {
			if n := steps[name][step.ID]; n > 0 {
				by = append(by, fmt.Sprintf("%s: %d", step.ID, n))
			}
		}
		fmt.Fprintf(out, "%s\t%d\t%d\t%d\t%s\n", name, rows(before, name), rows(after, name), len(unexplained[name]), strings.Join(by, ", "))
	}
	_ = out.Flush()
	fmt.Fprintf(w, "config files: %d before, %d after, %d unexplained\n", len(before.Files), len(after.Files), files)
	fmt.Fprintf(w, "unexplained differences: %d\n", len(report.Differences))
}

// writeDetails names each difference without its values: a key, or a file's path, only as a hash
// with the salt written beside it, so the owner can find the row.
func writeDetails(path string, report oldhome.Report) error {
	salt := ids.Token(26)
	hash := func(s string) string {
		sum := sha256.Sum256([]byte(salt + s))
		return hex.EncodeToString(sum[:8])
	}
	var b strings.Builder
	fmt.Fprintf(&b, "salt %s\n# what, table, column, sha256(salt + key)[:8]\n", salt)
	for _, d := range report.Differences {
		table, key := d.Table, d.Key
		if strings.HasSuffix(d.What, "file") {
			table, key = "-", d.Table
		}
		fmt.Fprintf(&b, "%s\t%s\t%s\t%s\n", d.What, table, d.Column, hash(key))
	}
	return os.WriteFile(path, []byte(b.String()), 0o600)
}
