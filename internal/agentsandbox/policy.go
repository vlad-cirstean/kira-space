// Package agentsandbox confines headless workflow agents with a generated macOS Seatbelt profile:
// builds the policy, renders SBPL, enforces on darwin, only declares elsewhere.
package agentsandbox

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

type Access string

const (
	AccessWrite Access = "write"
	AccessRead  Access = "read"
	AccessOff   Access = "off"
)

const GeneratorVersion = "kira-sbpl/1"

type Policy struct {
	RunID  string
	Access Access
	// Write are the delegated worktrees (write access); a rebase run lists its whole stack.
	Write  []string
	RunDir string
	Read   []string
	// ReadGiven are the read worktrees as the caller spelled them, where that differs from Read.
	ReadGiven []string
	Allow     []string
	DenyWrite []string
	Network   NetworkMode
	// Hosts are the owner's allowlist hosts, set only with the allowlist mode.
	Hosts []string
	// Harden adds the credential read denies, the SSH agent deny and the keychain write deny.
	Harden bool
	Git    []GitLayout
	// GitCommon are the git common dirs of the writable worktrees; the run writes them whole.
	GitCommon []string
	// GitProtect are the files through which git picks another config or gitdir (commondir,
	// gitdir, config.worktree, a linked worktree's .git pointer) that already exist; denied
	// rewrite and create, not unlink, so `git worktree remove` still works. A worktree created
	// during the run is not listed.
	GitProtect []string
	// Scratch is TMPDIR's parent: <AgentDir>/sandbox/<runID>.
	Scratch string
	// Cache is the shared build-cache root, <AgentDir>/sandbox-cache.
	Cache string
	// ConfigDir holds the run's --mcp-config files; only those files are readable, not the folder.
	ConfigDir string
	// ContextDir is the folder holding the run's agent context file; readable, never an --add-dir.
	ContextDir string
	// ReadFiles are single files the run reads (an interactive launch's MCP config and app
	// settings).
	ReadFiles []string
	// Ports are the loopback ports the run reaches: the kira-space MCP server, the allowlist proxy.
	Ports []int
}

// GitLayout locates a worktree's git directories; GitDir equals CommonDir for a main worktree.
type GitLayout struct {
	Worktree, GitDir, CommonDir string
}

func (g GitLayout) Linked() bool { return g.GitDir != g.CommonDir }

// NetworkOn reports whether the profile leaves the network open.
func (p Policy) NetworkOn() bool { return p.Network == NetworkOn }

type Input struct {
	RunID  string
	Access Access
	// Worktrees are the delegated worktrees: written with write access, read with read access.
	Worktrees []string
	// ReadWorktrees are always read-only (a smart step reads the task worktree while it writes its
	// own script folder).
	ReadWorktrees []string
	// GitRoots are repo roots outside Worktrees whose git common dirs the run writes; one that
	// is gone or not a repo is skipped.
	GitRoots []string
	// RunDir is the cwd; empty means Worktrees[0].
	RunDir      string
	Read, Allow []string
	// DenyWrite are files (they need not exist yet) the profile denies writes to, after every
	// allow.
	DenyWrite []string
	Network   NetworkMode
	Hosts     []string
	// Harden is the owner's opt-in for the extra denies; see Policy.Harden.
	Harden  bool
	Scratch string
	Cache   string
	// ConfigDir is the folder the run's MCP config files are written to: <run>-<n>.mcp.json and the
	// app settings files <run>-app.<role>.json.
	ConfigDir  string
	ContextDir string
	// ReadFiles are launch files outside ConfigDir's run-keyed names; each becomes a literal read
	// allow.
	ReadFiles []string
	Ports     []int
}

type Denial struct {
	At      time.Time `json:"at"`
	Op      string    `json:"op"`
	Target  string    `json:"target"`
	Process string    `json:"process"`
	// Count is how often this (op, target) occurred in the run so far; 1 marks the first.
	Count int `json:"count"`
}

func ExpandHome(p, home string) (string, error) {
	switch {
	case p == "~":
		return home, nil
	case strings.HasPrefix(p, "~/"):
		return filepath.Join(home, p[2:]), nil
	case filepath.IsAbs(p):
		return filepath.Clean(p), nil
	}
	return "", fmt.Errorf("path %q is not absolute", p)
}

// ResolvePolicy expands "~/", canonicalizes with EvalSymlinks (Seatbelt matches real paths: /var is
// /private/var) and probes each worktree's git layout.
func ResolvePolicy(in Input, rt Runtime) (Policy, []string, error) {
	if in.Access != AccessWrite && in.Access != AccessRead {
		return Policy{}, nil, fmt.Errorf("agentsandbox: no policy for access %q", in.Access)
	}
	if len(in.Worktrees) == 0 {
		return Policy{}, nil, errors.New("agentsandbox: a policy needs a worktree")
	}
	p := Policy{RunID: in.RunID, Access: in.Access, Network: in.Network, Hosts: in.Hosts, Harden: in.Harden, Ports: in.Ports}
	real := func(path string) (string, error) {
		abs, err := ExpandHome(path, rt.Home)
		if err != nil {
			return "", err
		}
		return filepath.EvalSymlinks(abs)
	}
	wts, err := realAll(real, in.Worktrees)
	if err != nil {
		return Policy{}, nil, err
	}
	ro, err := realAll(real, in.ReadWorktrees)
	if err != nil {
		return Policy{}, nil, err
	}
	if in.Access == AccessWrite {
		p.Write = wts
	} else {
		p.Read = appendUnique(p.Read, wts...)
	}
	p.Read = appendUnique(p.Read, ro...)
	p.ReadGiven = readGiven(in, rt.Home, p.Read)
	p.RunDir = wts[0]
	if in.RunDir != "" {
		r, err := real(in.RunDir)
		if err != nil {
			return Policy{}, nil, fmt.Errorf("agentsandbox: run dir %s: %w", in.RunDir, err)
		}
		p.RunDir = r
	}
	guard := newGuard(rt)
	readExtra, n1, err := extraPaths(real, in.Read, guard)
	if err != nil {
		return Policy{}, nil, err
	}
	allowExtra, n2, err := extraPaths(real, in.Allow, guard)
	if err != nil {
		return Policy{}, nil, err
	}
	notes := append(append([]string{}, n1...), n2...)
	p.Read = appendUnique(p.Read, readExtra...)
	if in.ConfigDir != "" {
		p.ConfigDir = realPath(filepath.Clean(in.ConfigDir))
	}
	if in.ContextDir != "" {
		p.ContextDir = realPath(filepath.Clean(in.ContextDir))
	}
	p.Allow = allowExtra
	if p.DenyWrite, err = resolveDenyWrite(in.DenyWrite, rt.Home); err != nil {
		return Policy{}, nil, err
	}
	notes = append(notes, resolveReadFiles(&p, real, in.ReadFiles)...)
	if err := ensureDirs(in, &p); err != nil {
		return Policy{}, nil, err
	}
	git, err := probeAll(append(append([]string{}, wts...), ro...))
	if err != nil {
		return Policy{}, nil, err
	}
	p.Git = git
	for _, g := range git {
		if containsPath(p.Write, g.Worktree) {
			p.GitCommon = appendUnique(p.GitCommon, g.CommonDir)
		}
	}
	for _, root := range in.GitRoots {
		r, err := real(root)
		if err != nil {
			continue
		}
		g, ok, err := ProbeGit(r)
		if err != nil || !ok {
			continue
		}
		if !slices.ContainsFunc(p.Git, func(l GitLayout) bool { return l.Worktree == g.Worktree }) {
			p.Git = append(p.Git, g)
		}
		p.GitCommon = appendUnique(p.GitCommon, g.CommonDir)
	}
	p.GitProtect = gitProtected(p.Git, p.GitCommon)
	return p, notes, nil
}

// gitPointerNames are the files inside a git dir through which git picks another gitdir or config.
var gitPointerNames = []string{"gitdir", "commondir", "config.worktree"}

// pointerFiles are gitPointerNames inside dir.
func pointerFiles(dir string) []string {
	out := make([]string, len(gitPointerNames))
	for i, n := range gitPointerNames {
		out[i] = filepath.Join(dir, n)
	}
	return out
}

// gitProtected lists the existing pointer files that redirect git's config lookup: the common
// dirs', each linked worktree entry's under them (other tasks' included) and each probed linked
// worktree's own `.git` file.
func gitProtected(layouts []GitLayout, commons []string) []string {
	var out []string
	for _, c := range commons {
		out = append(out, pointerFiles(c)...)
		entries, _ := os.ReadDir(filepath.Join(c, "worktrees"))
		for _, e := range entries {
			out = append(out, pointerFiles(filepath.Join(c, "worktrees", e.Name()))...)
		}
	}
	for _, g := range layouts {
		if g.Linked() {
			out = append(out, filepath.Join(g.Worktree, ".git"))
		}
	}
	return dedupe(out)
}

// resolveReadFiles adds each existing read-only file; a missing one yields a note.
func resolveReadFiles(p *Policy, real func(string) (string, error), files []string) []string {
	var notes []string
	for _, f := range files {
		r, err := real(f)
		if err != nil {
			notes = append(notes, i18n.T("backend.space.ade.sandbox.pathMissing.body", map[string]string{"path": f}))
			continue
		}
		p.ReadFiles = appendUnique(p.ReadFiles, r)
	}
	return notes
}

// resolveDenyWrite canonicalizes the folder of each file; the file itself may not exist yet.
func resolveDenyWrite(files []string, home string) ([]string, error) {
	var out []string
	for _, f := range files {
		abs, err := ExpandHome(f, home)
		if err != nil {
			return nil, err
		}
		dir, err := filepath.EvalSymlinks(filepath.Dir(abs))
		if err != nil {
			return nil, fmt.Errorf("agentsandbox: deny write %s: %w", f, err)
		}
		out = appendUnique(out, filepath.Join(dir, filepath.Base(abs)))
	}
	return out, nil
}

// guard holds the paths no read or allow entry may cover: the keychain directory, and the agent's
// config directories, whose hooks run unsandboxed.
type guard struct{ keychain, config []string }

func newGuard(rt Runtime) guard {
	home := rt.Home
	if home == "" {
		return guard{}
	}
	g := guard{keychain: fileservice.Spellings(filepath.Join(home, "Library", "Keychains"))}
	for _, d := range rt.Agent.ConfigDirs {
		g.config = append(g.config, fileservice.Spellings(d)...)
	}
	return g
}

func (g guard) covers(path string) bool {
	for _, p := range g.keychain {
		if under(path, p) || under(p, path) {
			return true
		}
	}
	for _, p := range g.config {
		if under(p, path) {
			return true
		}
	}
	return false
}

// extraPaths canonicalizes user paths: a missing one is skipped with a note, one covering a guarded
// path (home, ~/Library, agent config, keychain) errors.
func extraPaths(real func(string) (string, error), list []string, g guard) ([]string, []string, error) {
	var out, notes []string
	for _, e := range list {
		r, err := real(e)
		if err != nil {
			notes = append(notes, i18n.T("backend.space.ade.sandbox.pathMissing.body", map[string]string{"path": e}))
			continue
		}
		if g.covers(r) {
			return nil, nil, fmt.Errorf("agentsandbox: path %q is not allowed", e)
		}
		out = appendUnique(out, r)
	}
	return out, notes, nil
}

// realAll canonicalizes worktree paths, dropping duplicates.
// readGiven are the read worktrees' own spellings that resolved does not hold.
func readGiven(in Input, home string, resolved []string) []string {
	given := in.ReadWorktrees
	if in.Access == AccessRead {
		given = append(slices.Clone(in.Worktrees), given...)
	}
	var out []string
	for _, w := range given {
		if abs, err := ExpandHome(w, home); err == nil && !slices.Contains(resolved, abs) {
			out = appendUnique(out, abs)
		}
	}
	return out
}

func realAll(real func(string) (string, error), list []string) ([]string, error) {
	var out []string
	for _, w := range list {
		r, err := real(w)
		if err != nil {
			return nil, fmt.Errorf("agentsandbox: worktree %s: %w", w, err)
		}
		out = appendUnique(out, r)
	}
	return out, nil
}

func ensureDirs(in Input, p *Policy) error {
	for _, d := range []struct {
		src string
		dst *string
		sub string
	}{{in.Scratch, &p.Scratch, "tmp"}, {in.Cache, &p.Cache, ""}} {
		if d.src == "" {
			return errors.New("agentsandbox: scratch and cache directories are required")
		}
		if err := os.MkdirAll(filepath.Join(d.src, d.sub), 0o700); err != nil {
			return err
		}
		r, err := filepath.EvalSymlinks(d.src)
		if err != nil {
			return err
		}
		*d.dst = r
	}
	return nil
}

func probeAll(dirs []string) ([]GitLayout, error) {
	var out []GitLayout
	for _, w := range dirs {
		g, ok, err := ProbeGit(w)
		if err != nil {
			return nil, err
		}
		if ok {
			out = append(out, g)
		}
	}
	return out, nil
}

func appendUnique(list []string, add ...string) []string {
	for _, a := range add {
		dup := false
		for _, l := range list {
			if l == a {
				dup = true
				break
			}
		}
		if !dup {
			list = append(list, a)
		}
	}
	return list
}

// ProbeGit reads a worktree's .git: a file points at the linked gitdir, a directory marks a main
// worktree; ok is false for a non-checkout.
func ProbeGit(worktree string) (GitLayout, bool, error) {
	dotGit := filepath.Join(worktree, ".git")
	fi, err := os.Lstat(dotGit)
	if errors.Is(err, os.ErrNotExist) {
		return GitLayout{}, false, nil
	}
	if err != nil {
		return GitLayout{}, false, err
	}
	if fi.IsDir() {
		gd, err := filepath.EvalSymlinks(dotGit)
		if err != nil {
			return GitLayout{}, false, err
		}
		return GitLayout{Worktree: worktree, GitDir: gd, CommonDir: gd}, true, nil
	}
	raw, err := os.ReadFile(dotGit)
	if err != nil {
		return GitLayout{}, false, err
	}
	line, _, _ := strings.Cut(strings.TrimSpace(string(raw)), "\n")
	target, found := strings.CutPrefix(line, "gitdir:")
	if !found {
		return GitLayout{}, false, fmt.Errorf("agentsandbox: %s is not a gitdir pointer", dotGit)
	}
	target = strings.TrimSpace(target)
	if !filepath.IsAbs(target) {
		target = filepath.Join(worktree, target)
	}
	gd, err := filepath.EvalSymlinks(target)
	if err != nil {
		return GitLayout{}, false, err
	}
	common := gd
	if cd, err := os.ReadFile(filepath.Join(gd, "commondir")); err == nil {
		c := strings.TrimSpace(string(cd))
		if !filepath.IsAbs(c) {
			c = filepath.Join(gd, c)
		}
		if common, err = filepath.EvalSymlinks(c); err != nil {
			return GitLayout{}, false, err
		}
	}
	return GitLayout{Worktree: worktree, GitDir: gd, CommonDir: common}, true, nil
}
