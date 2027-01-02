package rig

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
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
	// Reference builds the Go package from the tree at KIRA_REFERENCE_DIR, the pinned old code, in
	// place of the current one.
	Reference bool

	once sync.Once
	dir  string
	path string
	err  error
}

// EnvReferenceDir is the path of a worktree of the pinned commit.
const EnvReferenceDir = "KIRA_REFERENCE_DIR"

const (
	modulePath    = "github.com/kirathecat/kira-studio/"
	runnerPackage = modulePath + "apps/kira-space/cmd/kira-runner"
)

// Headless is the Rust backend as its test program.
var Headless = &Program{Name: "kira-headless", Crate: "kira-headless"}

// ReleaseTool is the program the release workflows build the release index with.
var ReleaseTool = &Program{Name: "kira-release", Crate: "kira-release"}

var runner = &Program{Name: "kira-runner", Package: runnerPackage, Env: []string{"CGO_ENABLED=0"}, Reference: true}

// BuildRunner compiles kira-runner from the reference tree. Call it before rewriting HOME, so the
// build cache holds.
func BuildRunner(t testing.TB) string {
	t.Helper()
	return runner.Path(t)
}

var referenceSchemaLine = regexp.MustCompile(`(?m)^const Hash = "([0-9a-f]+)"$`)

// ReferenceSchema is the wire schema the reference was built from, which its backend demands in
// the handshake.
func ReferenceSchema(t testing.TB) string {
	t.Helper()
	dir, err := referenceDir(modulePath + "internal/wireschema")
	if err != nil {
		t.Fatal(err)
	}
	raw, err := os.ReadFile(filepath.Join(dir, "internal", "wireschema", "schema_gen.go"))
	if err != nil {
		t.Fatal(err)
	}
	m := referenceSchemaLine.FindSubmatch(raw)
	if m == nil {
		t.Fatalf("no schema hash in %s", dir)
	}
	return string(m[1])
}

// referenceDir is the reference checkout, holding what a build of pkg needs.
func referenceDir(pkg string) (string, error) {
	dir := os.Getenv(EnvReferenceDir)
	if dir == "" {
		return "", fmt.Errorf("%s is unset: set it to a worktree of the pinned reference commit (docs/DEV_ENVIRONMENT.md)", EnvReferenceDir)
	}
	if !filepath.IsAbs(dir) {
		return "", fmt.Errorf("%s=%q: want an absolute path", EnvReferenceDir, dir)
	}
	for _, need := range []string{"go.mod", filepath.FromSlash(strings.TrimPrefix(pkg, modulePath))} {
		if _, err := os.Stat(filepath.Join(dir, need)); err != nil {
			return "", fmt.Errorf("%s=%q is not a checkout with %s: %w", EnvReferenceDir, dir, pkg, err)
		}
	}
	if !strings.HasSuffix(pkg, "/cmd/kira-backend") {
		return dir, nil
	}
	// The Go backend embeds this untracked folder, and nothing is written here to make it.
	if _, err := os.Stat(filepath.Join(dir, "apps", "kira-space", "frontend", "dist-mobile")); err != nil {
		return "", fmt.Errorf("%s=%q has no frontend/dist-mobile, make it once (docs/DEV_ENVIRONMENT.md): %w", EnvReferenceDir, dir, err)
	}
	return dir, nil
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
	if p.Reference {
		dir, err := referenceDir(p.Package)
		if err != nil {
			return err
		}
		cmd.Dir = dir
	}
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
