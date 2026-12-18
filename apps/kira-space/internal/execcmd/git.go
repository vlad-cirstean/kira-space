package execcmd

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// git.go: network git in exec (fetch, pull, push, clone, remote queries); a hand-written
// classifier, since a verb's effect and legality depend on its flags (push --delete, force with
// lease). Local git runs in Bash; branch and worktree bookkeeping goes through state, whose
// GitCmd values ade builds itself.

var (
	reGitRev  = regexp.MustCompile(`^[A-Za-z0-9_@][A-Za-z0-9._/@^~{}:+*-]*$`)
	reGitName = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*$`)
	reGitPush = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*(:[A-Za-z0-9_][A-Za-z0-9._/-]*)?$`)
	reGitSha  = regexp.MustCompile(`^[0-9a-fA-F]{4,64}$`)
)

// GitOp names the shape of one classified git command; ade gates and reconciles by it. Switch,
// BranchRename and WorktreeAdd come only from state actions.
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

// gitFlagRec is one parsed flag element: its canonical name and whether a value is attached
// (--x=v).
type gitFlagRec struct {
	Canon    string
	Attached bool
}

func gitRefuse(format string, a ...any) *Refusal {
	return &Refusal{Code: "git", Binary: "git", Msg: "exec refused: " + fmt.Sprintf(format, a...) + ". Nothing ran."}
}

func gitHistory(what string) *Refusal {
	return gitRefuse("git %s is not supported: it overwrites history on the remote. Push with --force-with-lease", what)
}

// gitFlag is one allowed flag of an exec git verb: its canonical name and spellings, long first.
// Attached marks `--x[=V]`, a value attached with `=` or none.
type gitFlag struct {
	canon    string
	names    []string
	attached bool
}

// gitVerbFlags is the flat allow-list of exec git: each verb key maps to the only flags it accepts;
// the agent grammar derives from it. Any other flag is refused.
var gitVerbFlags = map[string][]gitFlag{
	"ls-remote": {{"heads", []string{"--heads"}, false}, {"tags", []string{"--tags"}, false}},
	"fetch": {
		{"all", []string{"--all"}, false}, {"tags", []string{"--tags"}, false},
		{"prune", []string{"--prune", "-p"}, false},
	},
	"pull": {{"ff-only", []string{"--ff-only"}, false}},
	"push": {
		{"set-upstream", []string{"--set-upstream", "-u"}, false},
		{"delete", []string{"--delete", "-d"}, false},
		{"force-with-lease", []string{"--force-with-lease"}, true},
	},
	"clone": nil,
}

// gitArgs are one verb's positionals and the allowed flags it carried, by canonical name.
type gitArgs struct {
	pos []string
	f   map[string]string
}

func (a gitArgs) has(n string) bool { _, ok := a.f[n]; return ok }

// parseFlags splits args against the verb's allow-list and records each flag for the card.
func (g *GitCmd) parseFlags(verb string, args []string) (gitArgs, error) {
	a := gitArgs{f: map[string]string{}}
	for _, s := range args {
		switch {
		case strings.ContainsRune(s, 0):
			return a, gitRefuse("git %s: argument holds a NUL byte", verb)
		case len(s) < 2 || s[0] != '-':
			a.pos = append(a.pos, s)
			continue
		}
		name, val, hasVal := strings.Cut(s, "=")
		i := slices.IndexFunc(gitVerbFlags[verb], func(f gitFlag) bool { return slices.Contains(f.names, name) })
		if i < 0 || (hasVal && !gitVerbFlags[verb][i].attached) {
			return a, gitRefuse("git %s: option %s is not supported; see the git grammar in the exec tool", verb, s)
		}
		canon := gitVerbFlags[verb][i].canon
		if _, seen := a.f[canon]; seen {
			return a, gitRefuse("git %s: option %s given twice", verb, name)
		}
		a.f[canon] = val
		if g.flags == nil {
			g.flags = map[string]gitFlagRec{}
		}
		g.flags[s] = gitFlagRec{canon, hasVal}
	}
	return a, nil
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
	Note:         "Network git only. Local git, worktrees, branches: Bash in your worktree, or state. No config or credential commands",
}

func init() {
	gitRenderer.Render = renderGit
	Register(Entry{
		Renderer:    gitRenderer,
		Label:       "git",
		Builtin:     true,
		Target:      TargetName,
		TargetLabel: "repository",
		Defaults:    Levels{Read: Allow, Write: Allow, Destructive: Allow},
	})
}

func renderGit(argv []string, _ RenderCtx) (Result, error) {
	g, err := ParseGit(argv)
	if err != nil {
		return Result{}, err
	}
	return Result{Binary: "git", Verb: g.Verb, Effect: g.Effect, Argv: argv}, nil
}

// ParseGit classifies one exec git argv (argv[0] is git): network verbs only.
func ParseGit(argv []string) (GitCmd, error) {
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
	if err := gitExecRoute(&g, rest); err != nil {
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
	gitBookkeepText = "git %s changes branches or worktrees: run it in Bash in your worktree, or use state worktree.add, branch.switch or branch.rename"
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

func (g *GitCmd) set(op string, e Effect) {
	g.Op, g.Effect = op, e
}

// CheckGitName and CheckGitRev validate a branch, remote or revision before it reaches git.
func CheckGitName(what, s string) error {
	if !reGitName.MatchString(s) || strings.Contains(s, "..") || strings.HasSuffix(s, "/") || strings.HasSuffix(s, ".lock") {
		return gitRefuse("%s %q is not a valid name", what, s)
	}
	return nil
}

func CheckGitRev(s string) error {
	if !reGitRev.MatchString(s) {
		return gitRefuse("revision %q is not accepted", s)
	}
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
	a, err := g.parseFlags("ls-remote", rest)
	if err != nil {
		return err
	}
	if len(a.pos) < 1 || len(a.pos) > 2 {
		return gitRefuse("git ls-remote takes REMOTE [PATTERN]")
	}
	// A configured remote name only: a URL could point anywhere and carry credentials.
	if err := CheckGitName("remote", a.pos[0]); err != nil {
		return err
	}
	g.Remote = a.pos[0]
	if len(a.pos) == 2 {
		if err := CheckGitRev(a.pos[1]); err != nil {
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
	if v == "push" {
		return gitPush(g, rest)
	}
	return gitFetchPull(g, v, rest)
}

// gitRemoteGuard refuses history-rewriting flags and refspecs before any parsing; only push takes
// --force and --force-with-lease, the latter with an optional attached BRANCH[:SHA].
func gitRemoteGuard(v string, rest []string) error {
	for _, r := range rest {
		switch {
		case v == "push" && (r == "--force-with-lease" || strings.HasPrefix(r, "--force-with-lease=") || r == "-f" || r == "--force"):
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

func gitFetchPull(g *GitCmd, verb string, rest []string) error {
	a, err := g.parseFlags(verb, rest)
	if err != nil {
		return err
	}
	second := map[string]string{"fetch": "REFSPEC", "pull": "BRANCH"}[verb]
	switch {
	case verb == "pull" && !a.has("ff-only"):
		return gitRefuse("git pull needs --ff-only")
	case len(a.pos) > 2:
		return gitRefuse("git %s takes [REMOTE [%s]]", verb, second)
	}
	if len(a.pos) > 0 {
		if err := CheckGitName("remote", a.pos[0]); err != nil {
			return err
		}
		g.Remote = a.pos[0]
	}
	if len(a.pos) == 2 && verb == "fetch" && !reGitPush.MatchString(a.pos[1]) {
		return gitRefuse("refspec %q is not accepted", a.pos[1])
	}
	if len(a.pos) == 2 && verb == "pull" {
		if err := CheckGitName("branch", a.pos[1]); err != nil {
			return err
		}
		g.Branch = a.pos[1]
	}
	if verb == "pull" {
		g.set(GitPull, Write)
	} else {
		g.set(GitFetch, Write)
	}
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
	// A plain force passes through to git; the card note comes from gitOutsideNotes.
	flags := slices.DeleteFunc(slices.Clone(rest), func(r string) bool { return r == "-f" || r == "--force" })
	a, err := g.parseFlags("push", flags)
	if err != nil {
		return err
	}
	if len(a.pos) != 2 {
		return gitRefuse("git push takes REMOTE BRANCH[:BRANCH], or --delete REMOTE NAME")
	}
	if err := CheckGitName("remote", a.pos[0]); err != nil {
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
		if err := gitLease(g, a.f["force-with-lease"]); err != nil {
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
	if CheckGitName("branch", branchShort(name)) != nil || (hasSha && !reGitSha.MatchString(sha)) {
		return gitRefuse("--force-with-lease=%s is not accepted: write BRANCH or BRANCH:SHA", ref)
	}
	g.LeaseRef = ref
	return nil
}

// gitGrammar renders the allow-list as optional flags: the short spelling when there is one.
func gitGrammar(flags []gitFlag) []string {
	out := make([]string, 0, len(flags))
	for _, f := range flags {
		name := f.names[0]
		for _, n := range f.names {
			if len(n) == 2 {
				name = n
			}
		}
		if f.attached {
			name += "[=BRANCH[:SHA]]"
		}
		out = append(out, "["+name+"]")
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
