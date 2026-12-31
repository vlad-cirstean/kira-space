// Command oldhomes makes the packed homes of released versions, for the upgrade tests:
//
//	bun run homes:make <tag>... | all
//
// It extracts the tag's sources to a temp folder, runs a seed test there with a build cache of its
// own, and packs what the tag's code wrote. Run it by hand; its output is committed.
package main

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"os/signal"
	"path"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gittree"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
	"github.com/kirathecat/kira-studio/internal/procgroup"
)

const (
	seedDir = "apps/kira-space/tools/oldhomes/testdata/seed/common"
	seedPkg = "apps/kira-space/internal/flows/seedhome"
	gib     = 1 << 30
	// Below startFree the tool does not start; below keepFree it empties its cache between tags.
	startFree = 5 * gib
	keepFree  = 6 * gib
)

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	err := run(ctx, os.Args[1:], os.Stdout)
	stop()
	if err != nil {
		fmt.Fprintln(os.Stderr, "oldhomes:", err)
		os.Exit(1)
	}
}

func run(ctx context.Context, tags []string, w io.Writer) (err error) {
	if len(tags) == 0 {
		return errors.New("name the tags, or all")
	}
	if len(tags) == 1 && tags[0] == "all" {
		tags = oldhome.Tags
	}
	for _, tag := range tags {
		if !slices.Contains(oldhome.Tags, tag) {
			return fmt.Errorf("%s is not in oldhome.Tags", tag)
		}
	}
	root, err := oldhome.RepoRoot()
	if err != nil {
		return err
	}
	work, err := os.MkdirTemp("", "kira-oldhomes-")
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, removeAll(work)) }()
	free, err := freeBytes(work)
	if err != nil {
		return err
	}
	if free < startFree {
		return fmt.Errorf("%d GB free, %d needed", free/gib, startFree/gib)
	}
	cache := filepath.Join(work, "gocache")
	for _, tag := range tags {
		if free, err = freeBytes(work); err != nil {
			return err
		}
		if free < keepFree {
			if err := removeAll(cache); err != nil {
				return err
			}
		}
		start := time.Now()
		size, err := make1(ctx, root, filepath.Join(work, tag), cache, tag)
		if err != nil {
			return fmt.Errorf("%s: %w", tag, err)
		}
		fmt.Fprintf(w, "%s: %d KB in %s\n", tag, size/1024, time.Since(start).Round(time.Second))
	}
	return nil
}

func freeBytes(dir string) (int64, error) {
	var st syscall.Statfs_t
	if err := syscall.Statfs(dir, &st); err != nil {
		return 0, err
	}
	return int64(st.Bavail) * int64(st.Bsize), nil //nolint:unconvert // Bsize is uint32 on macOS
}

// removeAll also removes read only trees, such as git's objects.
func removeAll(dir string) error {
	_ = filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err == nil && d.IsDir() {
			_ = os.Chmod(p, 0o700)
		}
		return nil
	})
	return os.RemoveAll(dir)
}

func make1(ctx context.Context, root, work, cache, tag string) (int, error) {
	defer func() { _ = removeAll(work) }()
	commit, err := resolve(root, tag)
	if err != nil {
		return 0, err
	}
	tree, out := filepath.Join(work, "tree"), filepath.Join(work, "out")
	if err := extract(root, tree, commit); err != nil {
		return 0, err
	}
	if err := copySeed(root, tree); err != nil {
		return 0, err
	}
	if err := os.MkdirAll(out, 0o700); err != nil {
		return 0, err
	}
	if err := seed(ctx, tree, cache, out, filepath.Join(work, "seed.log")); err != nil {
		return 0, err
	}
	return pack(root, out, tag, commit)
}

// resolve finds the tag's commit, fetching the tag if the checkout has none.
func resolve(root, tag string) (string, error) {
	rev := []string{"rev-parse", "--verify", "--quiet", tag + "^{commit}"}
	out, err := toolout.Read(root, nil, "git", rev...)
	if err != nil {
		if _, ferr := toolout.Read(root, nil, "git", "fetch", "--no-tags", "origin", "refs/tags/"+tag+":refs/tags/"+tag); ferr != nil {
			return "", ferr
		}
		out, err = toolout.Read(root, nil, "git", rev...)
	}
	return strings.TrimSpace(string(out)), err
}

// extract writes the sources a flow test compiles from; the web frontend and pictures are not.
func extract(root, tree, commit string) error {
	return gittree.Each(root, commit, func(name string, mode fs.FileMode, data []byte) error {
		if strings.HasPrefix(name, "apps/kira-space/frontend/") || path.Ext(name) == ".png" {
			return nil
		}
		p := filepath.Join(tree, filepath.FromSlash(name))
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			return err
		}
		return os.WriteFile(p, data, mode|0o600)
	})
}

func copySeed(root, tree string) error {
	files, err := filepath.Glob(filepath.Join(root, seedDir, "*.go"))
	if err != nil || len(files) == 0 {
		return fmt.Errorf("no seed sources in %s: %w", seedDir, err)
	}
	dir := filepath.Join(tree, seedPkg)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	for _, f := range files {
		b, err := os.ReadFile(f)
		if err != nil {
			return err
		}
		if err := os.WriteFile(filepath.Join(dir, filepath.Base(f)), b, 0o644); err != nil {
			return err
		}
	}
	return nil
}

func seed(ctx context.Context, tree, cache, out, logFile string) error {
	log, err := os.Create(logFile)
	if err != nil {
		return err
	}
	defer func() { _ = log.Close() }()
	argv := []string{"go", "test", "-tags", "server", "-vet=off", "-count=1", "-run", "^TestSeed$", "./" + seedPkg}
	env := append(os.Environ(), "GOCACHE="+cache, "KIRA_SEED_OUT="+out)
	exit, err := procgroup.RunSession(ctx, argv, procgroup.Opts{
		Dir: tree, Env: env, Stdout: log, Stderr: log, Timeout: 30 * time.Minute, Grace: 5 * time.Second,
	})
	if err == nil && (exit.Code != 0 || ctx.Err() != nil) {
		err = fmt.Errorf("the seed test failed with code %d", exit.Code)
	}
	if err != nil {
		b, _ := os.ReadFile(logFile)
		if len(b) > 8<<10 {
			b = b[len(b)-8<<10:]
		}
		return fmt.Errorf("%w\n%s", err, b)
	}
	return nil
}

// pack checks what the seed wrote and writes the home's archive.
func pack(root, out, tag, commit string) (int, error) {
	madeIn, err := os.ReadFile(filepath.Join(out, "root.txt"))
	if err != nil {
		return 0, err
	}
	state, err := oldhome.Read(filepath.Join(out, "space"))
	if err != nil {
		return 0, err
	}
	m := oldhome.Manifest{Tag: tag, Commit: commit, Versions: state.Versions, Rows: map[string]int{}, MadeAtMs: time.Now().UnixMilli()}
	for name, t := range state.Tables {
		m.Rows[name] = len(t.Rows)
		if len(t.Rows) == 0 {
			return 0, fmt.Errorf("table %s has no row", name)
		}
		for _, r := range t.Rows {
			for col := range r {
				if c := name + "." + col; oldhome.IsTimeColumn(col) && !slices.Contains(m.TimeColumns, c) {
					m.TimeColumns = append(m.TimeColumns, c)
				}
			}
			break
		}
	}
	slices.Sort(m.TimeColumns)
	if missing := oldhome.UnchangedSteps(state); len(missing) > 0 {
		return 0, fmt.Errorf("no row for the steps %v", missing)
	}
	list, err := os.ReadFile(filepath.Join(out, "sql-tables.txt"))
	if err != nil {
		return 0, err
	}
	m.SQLTables = strings.Fields(string(list))
	slices.Sort(m.SQLTables)
	m.SQLTables = slices.Compact(m.SQLTables)

	entries, err := collect(out, string(madeIn), &m)
	if err != nil {
		return 0, err
	}
	var buf bytes.Buffer
	if err := oldhome.Write(&buf, m, entries); err != nil {
		return 0, err
	}
	dest := filepath.Join(root, oldhome.HomesDir, tag+".tar.gz")
	if err := os.MkdirAll(filepath.Dir(dest), 0o755); err != nil {
		return 0, err
	}
	return buf.Len(), os.WriteFile(dest, buf.Bytes(), 0o644)
}

// collect reads the files to pack, with the folder they were made in replaced by the placeholder,
// and refuses any that names a person or this machine.
func collect(out, madeIn string, m *oldhome.Manifest) ([]oldhome.Entry, error) {
	host, err := os.Hostname()
	if err != nil {
		return nil, err
	}
	var entries []oldhome.Entry
	var private []string
	for _, top := range []string{"space", "home", "work"} {
		err := filepath.WalkDir(filepath.Join(out, top), func(p string, d fs.DirEntry, err error) error {
			if err != nil || !d.Type().IsRegular() {
				return err
			}
			data, err := os.ReadFile(p)
			if err != nil {
				return err
			}
			info, err := d.Info()
			if err != nil {
				return err
			}
			rel, err := filepath.Rel(out, p)
			if err != nil {
				return err
			}
			name := filepath.ToSlash(rel)
			// The databases are folded in; a WAL with content would be a lost write.
			if strings.HasSuffix(name, ".db-shm") || strings.HasSuffix(name, ".db-wal") && len(data) == 0 {
				return nil
			}
			if bytes.Contains(data, []byte(madeIn)) {
				if bytes.IndexByte(data, 0) >= 0 {
					return fmt.Errorf("%s: a binary file holds the folder it was made in", name)
				}
				data = bytes.ReplaceAll(data, []byte(madeIn), []byte(oldhome.Placeholder))
				m.PathFiles = append(m.PathFiles, name)
			}
			private = append(private, oldhome.Private(name, data, host)...)
			entries = append(entries, oldhome.Entry{Name: name, Mode: info.Mode().Perm(), Data: data})
			return nil
		})
		if err != nil {
			return nil, err
		}
	}
	if len(private) > 0 {
		return nil, fmt.Errorf("private content:\n%s", strings.Join(private, "\n"))
	}
	slices.Sort(m.PathFiles)
	return entries, nil
}
