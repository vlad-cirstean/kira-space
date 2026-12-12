package execcmd

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// git.go: network git in exec (fetch, pull, push, clone, remote queries); a hand-written
// classifier, since a verb's effect and legality depend on its flags (push --delete, force with
// lease). Local git runs in Bash; branch and worktree bookkeeping goes through state, whose argv
// ParseGitState classifies.

var (
	reGitRev  = regexp.MustCompile(`^[A-Za-z0-9_@][A-Za-z0-9._/@^~{}:+*-]*$`)
	reGitName = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*$`)
	reGitPush = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*(:[A-Za-z0-9_][A-Za-z0-9._/-]*)?$`)
	reGitSha  = regexp.MustCompile(`^[0-9a-fA-F]{4,64}$`)
)

// GitOp names the shape of one classified git command; ade gates and reconciles by it. Switch,
// BranchRename and WorktreeAdd come only from ParseGitState.
const (
	GitRead         = "read"
	GitSwitch       = "switch"       // switch of a branch, -c creates it
	GitBranchRename = "branch.mv"    // branch -m [OLD] NEW
	GitWorktreeAdd  = "worktree.add" // worktree add PATH ...
	GitFetch        = "fetch"
	GitPull         = "pull"
	GitPush         = "push"
	GitPushDelete   = "push.rm"
	GitClone        = "clone"
)

// GitCmd is one classified git command.
type GitCmd struct {
	Dir  string // -C
	Verb string
	// New is true when switch -c or worktree add -b creates Branch.
	New    bool
	Sub    string
	Op     string
	Effect Effect
	// Branch is the branch created, switched to, renamed to or pushed; From the rename source,
	// start point or push destination.
	Branch, From, Path, Remote string
	// URL and Target are a clone's source and its rule target (host/owner/repo); Path is the NAME.
	URL, Target string
	// Lease is a push with --force-with-lease; LeaseRef its attached BRANCH[:SHA], if any.
	Lease    bool
	LeaseRef string
	// preVerb counts argv elements before the verb (git, -C DIR, pager flags); flags records how
	// each flag element parsed, for the card.
	preVerb int
	flags   map[string]gitFlagRec
	// Argv is what Kira runs after `git` and `--no-pager`: the verb and arguments, without -C.
	Argv []string
}

// Tree reports whether the command touches HEAD, the index or the files of the folder it runs in.
func (g GitCmd) Tree() bool {
	return g.Op == GitSwitch || g.Op == GitPull
}

// gitFlagRec is one parsed flag element: its canonical name and whether it took the next element.
type gitFlagRec struct {
	Canon string
	// Next: value is the next element; Attached: part of this one (--x=v, -mfoo).
	Next, Attached bool
}

func (g *GitCmd) record(elem, canon string, next, attached bool) {
	if g.flags == nil {
		g.flags = map[string]gitFlagRec{}
	}
	g.flags[elem] = gitFlagRec{canon, next, attached}
}

func gitRefuse(format string, a ...any) *Refusal {
	return &Refusal{Code: "git", Binary: "git", Msg: "exec refused: " + fmt.Sprintf(format, a...) + ". Nothing ran."}
}

func gitHistory(what string) *Refusal {
	return gitRefuse("git %s is not supported: it overwrites history on the remote. Push with --force-with-lease", what)
}

// gitFlags is one verb's flag table: aliases map to a canonical name; repeat lists flags that may
// repeat.
type gitFlags struct {
	bools, vals, opts map[string]string
	repeat            map[string]bool
	groups            []gitGroup // declaration order, for the grammar text
}

// gitGroup is one table flag: its aliases and whether it takes a value (opt: an attached one
// only, `--x[=V]`).
type gitGroup struct {
	canon string
	names []string
	val   bool
	opt   bool
}

// gf builds a table from "--long/-s" groups; a trailing + marks a repeatable flag.
func gf(bools, vals string) gitFlags { return gfo(bools, vals, "") }

// gfo is gf plus flags whose value is optional and attached: `--x` or `--x=V`, never `--x V`.
func gfo(bools, vals, opts string) gitFlags {
	t := gitFlags{bools: map[string]string{}, vals: map[string]string{}, opts: map[string]string{}, repeat: map[string]bool{}}
	for dst, src := range map[*map[string]string]string{&t.bools: bools, &t.vals: vals, &t.opts: opts} {
		for _, grp := range strings.Fields(src) {
			rep := strings.HasSuffix(grp, "+")
			names := strings.Split(strings.TrimSuffix(grp, "+"), "/")
			canon := strings.TrimLeft(names[0], "-")
			t.repeat[canon] = rep
			t.groups = append(t.groups, gitGroup{canon, names, dst == &t.vals, dst == &t.opts})
			for _, n := range names {
				(*dst)[n] = canon
			}
		}
	}
	return t
}

type gitArgs struct {
	pos, after []string
	f          map[string][]string
}

func (a gitArgs) has(n string) bool { _, ok := a.f[n]; return ok }

func (a gitArgs) val(n string) string {
	if v := a.f[n]; len(v) > 0 {
		return v[len(v)-1]
	}
	return ""
}

// splitHint spells a short cluster or attached value (`-fdx`, `-mfix`) as separate words; empty
// otherwise.
func (t gitFlags) splitHint(s string) string {
	if strings.HasPrefix(s, "--") || len(s) < 3 {
		return ""
	}
	var out []string
	for j := 1; j < len(s); j++ {
		f := "-" + string(s[j])
		if _, ok := t.bools[f]; ok {
			out = append(out, f)
			continue
		}
		if _, ok := t.vals[f]; ok {
			return strings.Join(append(out, f, s[j+1:]), " ")
		}
		return ""
	}
	return strings.Join(out, " ")
}

func (t gitFlags) parse(g *GitCmd, verb string, args []string) (gitArgs, error) {
	a := gitArgs{f: map[string][]string{}}
	take := func(s, c string) error {
		if _, seen := a.f[c]; seen && !t.repeat[c] {
			return gitRefuse("git %s: option %s given twice", verb, s)
		}
		return nil
	}
	for i := 0; i < len(args); i++ {
		s := args[i]
		switch {
		case strings.ContainsRune(s, 0):
			return a, gitRefuse("git %s: argument holds a NUL byte", verb)
		case s == "--":
			a.after = append(a.after, args[i+1:]...)
			return a, nil
		case len(s) < 2 || s[0] != '-':
			a.pos = append(a.pos, s)
			continue
		}
		n, err := t.option(&a, g, verb, args, i, take)
		if err != nil {
			return a, err
		}
		if n > 0 {
			i += n - 1
			continue
		}
		if hint := t.splitHint(s); hint != "" {
			return a, gitRefuse("git %s: %q: write each flag as its own word (%s)", verb, s, hint)
		}
		return a, gitRefuse("git %s: option %s is not supported; see the git grammar in the exec tool", verb, s)
	}
	return a, nil
}

// option consumes the flag at args[i] into a and returns how many words it took; 0 when the flag is
// unknown.
func (t gitFlags) option(a *gitArgs, g *GitCmd, verb string, args []string, i int, take func(s, c string) error) (int, error) {
	s := args[i]
	if c, ok := t.bools[s]; ok {
		if err := take(s, c); err != nil {
			return 0, err
		}
		a.f[c] = append(a.f[c], "")
		g.record(s, c, false, false)
		return 1, nil
	}
	name, val, hasVal := s, "", false
	if strings.HasPrefix(s, "--") {
		name, val, hasVal = strings.Cut(s, "=")
	}
	if c, ok := t.opts[name]; ok {
		if err := take(name, c); err != nil {
			return 0, err
		}
		a.f[c] = append(a.f[c], val)
		g.record(s, c, false, hasVal)
		return 1, nil
	}
	c, ok := t.vals[name]
	if !ok {
		return 0, nil
	}
	if err := take(name, c); err != nil {
		return 0, err
	}
	n := 1
	if !hasVal {
		if i+1 >= len(args) {
			return 0, gitRefuse("git %s: %s needs a value", verb, name)
		}
		val = args[i+1]
		n = 2
		g.record(s, c, true, false)
	} else {
		g.record(s, c, false, true)
	}
	a.f[c] = append(a.f[c], val)
	return n, nil
}

// gitVerbFlags maps each exec git verb key to its accepted flags; the agent grammar derives
// from it.
var gitVerbFlags = map[string]gitFlags{
	"ls-remote": gf("--heads --tags", ""),
	"fetch":     gf("--all --tags --prune/-p", ""),
	"pull":      gf("--ff-only", ""),
	"push":      gfo("--set-upstream/-u --delete/-d", "", "--force-with-lease"),
	"clone":     gf("", ""),
}

// gitStateFlags are the tables of the argv state actions build; never rendered as grammar.
var gitStateFlags = map[string]gitFlags{
	"switch":       gf("", "--create/-c"),
	"branch":       gf("--move/-m", ""),
	"worktree add": gf("", "-b"),
}

var gitRenderer = Renderer{
	Binary: "git",
	Global: []string{"dir"},
	Flags:  []Flag{{Long: "dir", Short: "C", Meta: "DIR", Field: FieldNone}},
	Verbs: []Verb{
		{Names: []string{"remote"}, Effect: Read, Args: "[-v] | show NAME", Pos: []string{"args"}, Max: -1},
		{Names: []string{"ls-remote"}, Effect: Read, Args: "REMOTE [PATTERN]", Pos: []string{"remote", "pattern"}, Max: -1},
		{Names: []string{"fetch"}, Effect: Write, Args: "[REMOTE [REFSPEC]]", Pos: []string{"remote", "refspec"}, Max: -1},
		{Names: []string{"pull"}, Effect: Write, Args: "[REMOTE [BRANCH]]", Pos: []string{"remote", "branch"}, Max: -1},
		{Names: []string{"clone"}, Effect: Write, Args: "URL [NAME]", Pos: []string{"url", "name"}, Max: -1},
		{Names: []string{"push"}, Effect: Destructive, Args: "REMOTE BRANCH[:BRANCH]", Pos: []string{"remote", "branch"}, Max: -1},
	},
	Notes:        gitNotes,
	OutsideNotes: gitOutsideNotes,
	Note:         "Network git only. Local git: Bash in your worktree. Worktrees, branches: state. --force-with-lease always asks. No config or credential commands",
}

func init() {
	gitRenderer.Render = renderGit
	Register(Entry{
		Renderer:    gitRenderer,
		Label:       "git",
		Builtin:     true,
		Target:      TargetName,
		TargetLabel: "repository",
		Defaults:    Levels{Read: Allow, Write: Allow, Destructive: Ask},
	})
}

func renderGit(argv []string, _ RenderCtx) (Result, error) {
	g, err := ParseGit(argv)
	if err != nil {
		return Result{}, err
	}
	return Result{Binary: "git", Verb: g.Verb, Effect: g.Effect, Argv: argv, Prompt: g.Lease}, nil
}

// ParseGit classifies one exec git argv (argv[0] is git): network verbs only.
func ParseGit(argv []string) (GitCmd, error) {
	return parseGitArgv(argv, gitExecRoute)
}

// ParseGitState classifies a git argv Kira builds for a state action: worktree add, switch,
// branch -m. Agent argv never reaches it.
func ParseGitState(argv []string) (GitCmd, error) {
	return parseGitArgv(argv, gitStateRoute)
}

func parseGitArgv(argv []string, dispatch func(*GitCmd, []string) error) (GitCmd, error) {
	var g GitCmd
	if err := noTemplates(gitRenderer, argv); err != nil {
		return g, err
	}
	args := argv[1:]
	for len(args) > 0 && strings.HasPrefix(args[0], "-") {
		switch a := args[0]; {
		case a == "--no-pager":
			args = args[1:]
		case a == "-C":
			if len(args) < 2 || g.Dir != "" || strings.HasPrefix(args[1], "-") {
				return g, gitRefuse("git -C needs one directory")
			}
			g.Dir, args = args[1], args[2:]
		default:
			return g, gitRefuse("git option %s is not allowed (only -C DIR); config and paths come from the repository", a)
		}
	}
	if len(args) == 0 {
		return g, gitRefuse("missing git subcommand")
	}
	g.preVerb = len(argv) - len(args) // elements before the verb, argv[0] included
	g.Verb = args[0]
	rest := args[1:]
	if err := dispatch(&g, rest); err != nil {
		return g, err
	}
	if g.Argv == nil {
		g.Argv = append([]string{g.Verb}, rest...)
	}
	return g, nil
}

// gitLocalVerbs run in Bash in the task worktree, never through exec.
var gitLocalVerbs = []string{
	"status", "diff", "log", "show", "blame", "grep", "rev-parse", "merge-base", "ls-files", "ls-tree", "describe",
	"rev-list", "shortlog", "reflog", "add", "rm", "mv", "restore", "commit", "merge", "rebase", "cherry-pick", "revert",
	"stash", "tag", "clean", "reset", "am", "apply", "bisect", "cat-file", "diff-tree", "format-patch", "gc", "prune",
	"filter-branch", "filter-repo", "replace", "update-ref", "notes", "symbolic-ref", "pack-refs", "fast-import",
	"range-diff", "sparse-checkout", "submodule", "bundle", "archive", "worktree-prune", "fsck", "count-objects",
}

const (
	gitLocalText    = "git %s is local: run it in Bash in your worktree. exec git is for fetch, pull, push, clone and remote queries"
	gitBookkeepText = "git %s changes branches or worktrees: use state worktree.add, branch.switch or branch.rename; Kira tracks branches and worktrees only from state"
)

func gitExecRoute(g *GitCmd, rest []string) error {
	switch v := g.Verb; {
	case slices.Contains([]string{"config", "credential", "credential-store", "credential-cache", "credential-manager", "credential-osxkeychain", "credential-manager-core"}, v):
		return credential("git", "git "+v)
	case v == "fetch" || v == "pull" || v == "push":
		return gitRemoteOp(g, rest)
	case v == "clone":
		return gitClone(g, rest)
	case v == "ls-remote":
		return gitLsRemote(g, rest)
	case v == "remote":
		return gitRemote(g, rest)
	case v == "worktree" || v == "switch" || (v == "checkout" && gitHasCreateFlag(rest)) || (v == "branch" && gitBranchBookkeeping(rest)):
		return gitRefuse(gitBookkeepText, v)
	case v == "checkout" || v == "branch" || slices.Contains(gitLocalVerbs, v):
		return gitRefuse(gitLocalText, v)
	}
	return gitRefuse("git subcommand %q is not supported. %s", g.Verb, verbNames(gitRenderer))
}

func gitHasCreateFlag(rest []string) bool {
	return slices.ContainsFunc(rest, func(r string) bool { return r == "-b" || r == "-B" || r == "--orphan" })
}

// gitBranchBookkeeping reports a branch call that creates, renames or copies a branch; a listing,
// a delete or a read stays local.
func gitBranchBookkeeping(rest []string) bool {
	positional := false
	for _, r := range rest {
		switch r {
		case "-m", "-M", "--move", "-c", "-C", "--copy":
			return true
		case "-d", "-D", "--delete", "-l", "--list", "-a", "--all", "-r", "--remotes", "-v", "-vv", "--verbose", "--show-current", "--contains", "--merged", "--no-merged":
			return false
		}
		if !strings.HasPrefix(r, "-") {
			positional = true
		}
	}
	return positional
}

func gitStateRoute(g *GitCmd, rest []string) error {
	switch g.Verb {
	case "worktree":
		return gitWorktree(g, rest)
	case "switch":
		return gitSwitch(g, rest)
	case "branch":
		return gitBranch(g, rest)
	}
	return gitRefuse("git %s is not a state action", g.Verb)
}

func (g *GitCmd) set(op string, e Effect) {
	g.Op, g.Effect = op, e
}

func gitName(what, s string) error {
	if !reGitName.MatchString(s) || strings.Contains(s, "..") || strings.HasSuffix(s, "/") || strings.HasSuffix(s, ".lock") {
		return gitRefuse("%s %q is not a valid name", what, s)
	}
	return nil
}

func gitRev(s string) error {
	if !reGitRev.MatchString(s) {
		return gitRefuse("revision %q is not accepted", s)
	}
	return nil
}

func gitNames(kind string, names []string) error {
	for _, n := range names {
		if err := gitName(kind, n); err != nil {
			return err
		}
	}
	return nil
}

func gitSwitch(g *GitCmd, rest []string) error {
	a, err := gitStateFlags["switch"].parse(g, "switch", rest)
	if err != nil {
		return err
	}
	if len(a.after) > 0 {
		return gitRefuse("git switch takes no paths")
	}
	if newName := a.val("create"); newName != "" {
		if err := gitName("branch", newName); err != nil {
			return err
		}
		if len(a.pos) > 1 {
			return gitRefuse("git switch -c takes one start point")
		}
		g.Branch, g.New = newName, true
		g.set(GitSwitch, Write)
		if len(a.pos) == 1 {
			if err := gitRev(a.pos[0]); err != nil {
				return err
			}
			g.From = a.pos[0]
		}
		return nil
	}
	if len(a.pos) != 1 {
		return gitRefuse("git switch needs one branch, or -c NEW [START]")
	}
	if err := gitName("branch", a.pos[0]); err != nil {
		return err
	}
	g.Branch = a.pos[0]
	g.set(GitSwitch, Write)
	return nil
}

func gitBranch(g *GitCmd, rest []string) error {
	a, err := gitStateFlags["branch"].parse(g, "branch", rest)
	if err != nil {
		return err
	}
	pos := a.pos
	if !a.has("move") || len(pos) < 1 || len(pos) > 2 {
		return gitRefuse("git branch -m takes [OLD] NEW")
	}
	if err := gitNames("branch", pos); err != nil {
		return err
	}
	g.Branch = pos[len(pos)-1]
	if len(pos) == 2 {
		g.From = pos[0]
	}
	g.set(GitBranchRename, Write)
	return nil
}

func gitWorktree(g *GitCmd, rest []string) error {
	if len(rest) == 0 || rest[0] != "add" {
		return gitRefuse("git worktree add is the only worktree action")
	}
	g.Sub, rest = "add", rest[1:]
	a, err := gitStateFlags["worktree add"].parse(g, "worktree add", rest)
	if err != nil {
		return err
	}
	if len(a.pos) < 1 || len(a.pos) > 2 || len(a.after) > 0 {
		return gitRefuse("git worktree add takes PATH [-b NEW] [BRANCH|START]")
	}
	g.Path = a.pos[0]
	if len(a.pos) == 2 {
		if err := gitRev(a.pos[1]); err != nil {
			return err
		}
		g.From = a.pos[1]
	}
	if a.has("b") {
		if err := gitName("branch", a.val("b")); err != nil {
			return err
		}
		g.Branch, g.New = a.val("b"), true
	} else if g.From != "" {
		g.Branch = g.From
	}
	g.set(GitWorktreeAdd, Write)
	g.Argv = append([]string{"worktree", "add"}, rest...)
	return nil
}

func gitRemote(g *GitCmd, rest []string) error {
	if len(rest) == 0 || (len(rest) == 1 && (rest[0] == "-v" || rest[0] == "--verbose")) {
		g.set(GitRead, Read)
		return nil
	}
	if rest[0] == "show" && len(rest) == 2 && reGitName.MatchString(rest[1]) {
		g.Sub = "show"
		g.set(GitRead, Read)
		return nil
	}
	return gitRefuse("git remote supports -v and show NAME only; remote URLs can hold credentials")
}

func gitLsRemote(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["ls-remote"].parse(g, "ls-remote", rest)
	if err != nil {
		return err
	}
	if len(a.pos) < 1 || len(a.pos) > 2 || len(a.after) > 0 {
		return gitRefuse("git ls-remote takes REMOTE [PATTERN]")
	}
	// A configured remote name only: a URL could point anywhere and carry credentials.
	if err := gitName("remote", a.pos[0]); err != nil {
		return err
	}
	g.Remote = a.pos[0]
	if len(a.pos) == 2 {
		if err := gitRev(a.pos[1]); err != nil {
			return err
		}
	}
	g.set(GitRead, Read)
	return nil
}

func gitRemoteOp(g *GitCmd, rest []string) error {
	v := g.Verb
	if err := gitRemoteGuard(v, rest); err != nil {
		return err
	}
	switch v {
	case "fetch":
		return gitFetch(g, rest)
	case "pull":
		return gitPull(g, rest)
	}
	return gitPush(g, rest)
}

// gitRemoteGuard refuses history-rewriting flags and refspecs before any parsing; only push takes
// --force-with-lease, with an optional attached BRANCH[:SHA].
func gitRemoteGuard(v string, rest []string) error {
	for _, r := range rest {
		switch {
		case v == "push" && (r == "--force-with-lease" || strings.HasPrefix(r, "--force-with-lease=")):
		case r == "-f" || r == "--force" || strings.HasPrefix(r, "--force-with-lease") || strings.HasPrefix(r, "--force-if-includes"):
			if v != "push" {
				return gitRefuse("git %s %s is not supported", v, r)
			}
			return gitHistory(v + " " + r)
		case r == "--mirror" || (v == "push" && (r == "--all" || r == "--prune")):
			return gitHistory(v + " " + r)
		case strings.HasPrefix(r, "+") || strings.Contains(r, ":+"):
			return gitHistory("push of a +refspec")
		case v == "pull" && (r == "--rebase" || r == "-r" || r == "--rebase=true"):
			return gitHistory("pull --rebase")
		}
	}
	return nil
}

func gitFetch(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["fetch"].parse(g, "fetch", rest)
	if err != nil {
		return err
	}
	if len(a.pos) > 2 {
		return gitRefuse("git fetch takes [REMOTE [REFSPEC]]")
	}
	for i, p := range a.pos {
		if i == 0 {
			if err := gitName("remote", p); err != nil {
				return err
			}
			g.Remote = p
		} else if !reGitPush.MatchString(p) {
			return gitRefuse("refspec %q is not accepted", p)
		}
	}
	g.set(GitFetch, Write)
	return nil
}

func gitPull(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["pull"].parse(g, "pull", rest)
	if err != nil {
		return err
	}
	if !a.has("ff-only") {
		return gitRefuse("git pull needs --ff-only")
	}
	if len(a.pos) > 2 {
		return gitRefuse("git pull takes [REMOTE [BRANCH]]")
	}
	if len(a.pos) > 0 {
		if err := gitName("remote", a.pos[0]); err != nil {
			return err
		}
		g.Remote = a.pos[0]
	}
	if len(a.pos) > 1 {
		if err := gitName("branch", a.pos[1]); err != nil {
			return err
		}
		g.Branch = a.pos[1]
	}
	g.set(GitPull, Write)
	return nil
}

// branchShort drops one refs/heads/ or heads/ qualifier: git reads both as the same branch, so a
// reserved-branch check needs the short name.
func branchShort(name string) string {
	if n, ok := strings.CutPrefix(name, "refs/heads/"); ok {
		return n
	}
	return strings.TrimPrefix(name, "heads/")
}

func cmpStr(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func gitPush(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["push"].parse(g, "push", rest)
	if err != nil {
		return err
	}
	if len(a.pos) != 2 || len(a.after) > 0 {
		return gitRefuse("git push takes REMOTE BRANCH[:BRANCH], or --delete REMOTE NAME")
	}
	if err := gitName("remote", a.pos[0]); err != nil {
		return err
	}
	g.Remote = a.pos[0]
	ref := a.pos[1]
	if !reGitPush.MatchString(ref) {
		return gitRefuse("push refspec %q is not accepted (no +, no empty source: delete with --delete REMOTE NAME)", ref)
	}
	if a.has("force-with-lease") {
		if a.has("delete") {
			return gitRefuse("git push --delete takes no --force-with-lease")
		}
		if err := gitLease(g, a.val("force-with-lease")); err != nil {
			return err
		}
	}
	if a.has("delete") {
		if strings.Contains(ref, ":") {
			return gitRefuse("git push --delete takes a bare branch name")
		}
		g.Branch = branchShort(ref)
		g.set(GitPushDelete, Destructive)
		return nil
	}
	src, dst, _ := strings.Cut(ref, ":")
	src, dst = branchShort(src), branchShort(dst)
	g.Branch = src
	g.From = cmpStr(dst, src)
	g.set(GitPush, Destructive)
	return nil
}

// gitLease validates the attached BRANCH[:SHA] of --force-with-lease.
func gitLease(g *GitCmd, ref string) error {
	g.Lease = true
	if ref == "" {
		return nil
	}
	name, sha, hasSha := strings.Cut(ref, ":")
	if gitName("branch", branchShort(name)) != nil || (hasSha && !reGitSha.MatchString(sha)) {
		return gitRefuse("--force-with-lease=%s is not accepted: write BRANCH or BRANCH:SHA", ref)
	}
	g.LeaseRef = ref
	return nil
}

// gitMeta names a value flag's value in the grammar; the default is VAL.
var gitMeta = map[string]string{"force-with-lease": "BRANCH[:SHA]"}

// grammar renders the table as optional flags: the short spelling when there is one.
func (t gitFlags) grammar() []string {
	out := make([]string, 0, len(t.groups))
	for _, g := range t.groups {
		name := g.names[0]
		for _, n := range g.names {
			if len(n) == 2 {
				name = n
			}
		}
		switch {
		case g.opt:
			name += "[=" + gitMeta[g.canon] + "]"
		case g.val:
			meta := gitMeta[g.canon]
			if meta == "" {
				meta = "VAL"
			}
			name += " " + meta
		}
		name = "[" + name + "]"
		if t.repeat[g.canon] {
			name += "..."
		}
		out = append(out, name)
	}
	return out
}

// gitVerbKeys lists the gitVerbFlags keys one verb entry covers.
func gitVerbKeys(v Verb) []string {
	var keys []string
	for _, n := range v.Names {
		if len(v.Subs) == 0 {
			keys = append(keys, n)
		}
		for _, sub := range v.Subs {
			keys = append(keys, n+" "+sub)
		}
	}
	return keys
}
