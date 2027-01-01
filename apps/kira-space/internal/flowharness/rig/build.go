package rig

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
)

// Program is a program built at most once per test process, renamed into place.
type Program struct {
	// Name is the file name, Package the import path, Tags the build tags.
	Name, Package, Tags string
	// Env is added to the build's environment.
	Env []string
	// Crate, when set, is built with cargo from the GPUI workspace in place of a Go package. Name
	// is the binary it makes.
	Crate string

	once sync.Once
	dir  string
	path string
	err  error
}

var runner = &Program{Name: "kira-runner", Package: "github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-runner", Env: []string{"CGO_ENABLED=0"}}

// BuildRunner compiles kira-runner. Call it before rewriting HOME, so the build cache holds.
func BuildRunner(t testing.TB) string {
	t.Helper()
	return runner.Path(t)
}

// Path builds the program and returns where it is.
func (p *Program) Path(t testing.TB) string {
	t.Helper()
	p.once.Do(func() { p.err = p.build() })
	if p.err != nil {
		t.Fatalf("build %s: %v", p.Name, p.err)
	}
	return p.path
}

func (p *Program) build() error {
	dir, err := os.MkdirTemp("", "ksf-"+p.Name)
	if err != nil {
		return err
	}
	p.dir = dir
	AtExit(func() { _ = os.RemoveAll(dir) })
	partial := filepath.Join(dir, p.Name+".partial")
	if p.Crate != "" {
		err = p.cargo(partial)
	} else {
		err = p.goBuild(partial)
	}
	if err != nil {
		return err
	}
	p.path = filepath.Join(dir, p.Name)
	return os.Rename(partial, p.path)
}

func (p *Program) env() []string {
	base := buildEnv
	if base == nil {
		base = os.Environ()
	}
	return append(slices.Clip(base), p.Env...)
}

func (p *Program) goBuild(out string) error {
	args := []string{"build", "-o", out}
	if p.Tags != "" {
		args = append(args, "-tags", p.Tags)
	}
	cmd := exec.Command("go", append(args, p.Package)...)
	cmd.Env = p.env()
	if output, err := cmd.CombinedOutput(); err != nil {
		return fmt.Errorf("%w\n%s", err, output)
	}
	return nil
}

// cargo builds through scripts/cargo.sh, which holds the shared target directory and the compile
// gate, then copies the binary out: another worktree's build replaces the one in that directory.
func (p *Program) cargo(out string) error {
	root, err := exec.Command("git", "rev-parse", "--show-toplevel").Output()
	if err != nil {
		return fmt.Errorf("find the checkout: %w", err)
	}
	script := filepath.Join(strings.TrimSpace(string(root)), "scripts", "cargo.sh")
	build := exec.Command("sh", script, "build", "--locked", "-p", p.Crate+"@0.0.0")
	build.Dir = strings.TrimSpace(string(root))
	build.Env = p.env()
	if output, err := build.CombinedOutput(); err != nil {
		return fmt.Errorf("%w\n%s", err, output)
	}
	where := exec.Command("sh", script, "target-dir")
	where.Dir = build.Dir
	target, err := where.Output()
	if err != nil {
		return fmt.Errorf("cargo target directory: %w", err)
	}
	binary, err := os.ReadFile(filepath.Join(strings.TrimSpace(string(target)), "debug", p.Name))
	if err != nil {
		return err
	}
	return os.WriteFile(out, binary, 0o755)
}
