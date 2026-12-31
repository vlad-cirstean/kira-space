package rig

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"testing"
)

// Program is a Go program built at most once per test process, renamed into place.
type Program struct {
	// Name is the file name, Package the import path, Tags the build tags.
	Name, Package, Tags string
	// Env is added to the build's environment.
	Env []string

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
	args := []string{"build", "-o", partial}
	if p.Tags != "" {
		args = append(args, "-tags", p.Tags)
	}
	cmd := exec.Command("go", append(args, p.Package)...)
	cmd.Env = append(os.Environ(), p.Env...)
	if out, err := cmd.CombinedOutput(); err != nil {
		return fmt.Errorf("%w\n%s", err, out)
	}
	p.path = filepath.Join(dir, p.Name)
	return os.Rename(partial, p.path)
}
