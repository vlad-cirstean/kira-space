package rig

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// HomeOptions chooses what a Home puts on PATH.
type HomeOptions struct {
	// NoGh leaves gh off PATH entirely, system installs included.
	NoGh bool
	// OpenCode puts the fake opencode on PATH; else a system one is hidden.
	OpenCode bool
	// FakeDocker links the test binary as `docker`, answered by the scenario's Docker rules.
	FakeDocker bool
	// GitGate puts a git wrapper first on PATH: `worktree add` and `worktree remove` log
	// `start <repo>` to GitGate/log, wait for GitGate/release, log `end <repo>`, then run real
	// git. A file GitGate/fail-<repo dir name> makes that repo's `worktree remove` exit 1.
	GitGate string
}

// Dirs is one test's temporary world. Root is short: t.TempDir paths on macOS exceed the 104-byte
// unix socket limit.
type Dirs struct {
	Root, Home, SpaceHome, Work, BinDir, FakeDir string

	path string // PATH for the app under test
}

// NewHome makes the directories, a git identity, the login shell's PATH fix and the fake CLIs, and
// removes it all at cleanup. It reads the current PATH and sets no variable.
func NewHome(t testing.TB, o HomeOptions) *Dirs {
	t.Helper()
	root, err := os.MkdirTemp("", "ksf")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.RemoveAll(root) })
	h := &Dirs{
		Root: root, Home: filepath.Join(root, "home"), SpaceHome: filepath.Join(root, "space"),
		Work: filepath.Join(root, "work"), BinDir: filepath.Join(root, "bin"), FakeDir: filepath.Join(root, "fake"),
	}
	for _, d := range []string{h.Home, h.Work, h.BinDir, h.FakeDir} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	h.writeHome(t)
	h.writeBin(t, o)
	h.path = h.BinDir + string(os.PathListSeparator) + h.pathTail(t, o)
	return h
}

// Env is the variables that point a process at this home. The fake scenario and the secret store
// switch are the harness's to add.
func (h *Dirs) Env() map[string]string {
	return map[string]string{
		"KIRA_SPACE_HOME":     h.SpaceHome,
		"HOME":                h.Home,
		"XDG_CONFIG_HOME":     filepath.Join(h.Home, ".config"),
		"GIT_CONFIG_NOSYSTEM": "1",
		"GIT_CONFIG_GLOBAL":   filepath.Join(h.Home, ".gitconfig"),
		"PATH":                h.path,
		"TZ":                  "UTC",
		fakeagent.EnvDir:      h.FakeDir,
	}
}

// gitConfig is the only git configuration a test sees.
const gitConfig = "[user]\n\tname = Test Author\n\temail = author@example.com\n[init]\n\tdefaultBranch = main\n" +
	"[commit]\n\tgpgsign = false\n[protocol \"file\"]\n\tallow = always\n"

// writeHome writes a git identity and the PTY login-shell PATH fix: login shells reorder PATH,
// losing an env prefix.
func (h *Dirs) writeHome(t testing.TB) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(h.Home, ".gitconfig"), []byte(gitConfig), 0o644); err != nil {
		t.Fatal(err)
	}
	profile := fmt.Sprintf("export PATH=%q:\"$PATH\"\n", h.BinDir)
	for _, f := range []string{".bash_profile", ".zprofile", ".profile"} {
		if err := os.WriteFile(filepath.Join(h.Home, f), []byte(profile), 0o644); err != nil {
			t.Fatal(err)
		}
	}
}

// writeBin links the test binary as claude, gh and kubectl; Main plays the fake agent under either
// name.
func (h *Dirs) writeBin(t testing.TB, o HomeOptions) {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	tools := []string{"fake-mcp", "kubectl", fakeagent.Persona, "claude"}
	if o.OpenCode {
		tools = append(tools, "opencode")
	}
	if o.FakeDocker {
		tools = append(tools, "docker")
	}
	if !o.NoGh {
		tools = append(tools, "gh")
	}
	for _, tool := range tools {
		if err := os.Symlink(self, filepath.Join(h.BinDir, tool)); err != nil {
			t.Fatal(err)
		}
	}
	if o.GitGate != "" {
		writeGitGate(t, h.BinDir, o.GitGate)
	}
}

// pathTail is the inherited PATH, or a wrapper directory for every executable except gh, claude
// and opencode when one of them must stay hidden.
func (h *Dirs) pathTail(t testing.TB, o HomeOptions) string {
	t.Helper()
	inherited := os.Getenv("PATH")
	if _, err := exec.LookPath("opencode"); err != nil || o.OpenCode {
		if !o.NoGh {
			return inherited
		}
	}
	clean := filepath.Join(h.Root, "pathbin")
	if err := os.MkdirAll(clean, 0o755); err != nil {
		t.Fatal(err)
	}
	for _, dir := range filepath.SplitList(inherited) {
		entries, err := os.ReadDir(dir)
		if err != nil {
			continue
		}
		for _, e := range entries {
			name := e.Name()
			if name == "gh" || name == "claude" || name == "opencode" || e.IsDir() {
				continue
			}
			target := filepath.Join(dir, name)
			if st, err := os.Stat(target); err != nil || st.Mode()&0o111 == 0 {
				continue
			}
			wrapper := filepath.Join(clean, name)
			if _, err := os.Lstat(wrapper); err == nil {
				continue
			}
			_ = os.WriteFile(wrapper, []byte("#!/bin/sh\nexec "+shellQuote(target)+" \"$@\"\n"), 0o755)
		}
	}
	return clean
}

func shellQuote(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }

// Environ is Env in a process environment's form.
func (h *Dirs) Environ() []string {
	env := h.Env()
	out := make([]string, 0, len(env))
	for name, value := range env {
		out = append(out, name+"="+value)
	}
	return out
}
