package execcmd

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
	"time"
)

// git.go: plain git in exec. The table is a hand-written classifier, not the generic verb table: a
// git verb's effect and legality depend on its flags (branch -d, push --delete, stash drop).

var (
	reGitRev   = regexp.MustCompile(`^[A-Za-z0-9_@][A-Za-z0-9._/@^~{}:+*-]*$`)
	reGitLines = regexp.MustCompile(`^\d{1,6}(,\d{1,6})?$`)
	reGitName  = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*$`)
	reGitPush  = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*(:[A-Za-z0-9_][A-Za-z0-9._/-]*)?$`)
)

// GitOp names the shape of one classified git command; ade gates and reconciles by it.
const (
	GitRead         = "read"
	GitSwitch       = "switch"       // switch or checkout of a branch, -c/-b creates it
	GitBranchNew    = "branch.new"   // branch NEW [START]
	GitBranchRename = "branch.mv"    // branch -m [OLD] NEW
	GitBranchDelete = "branch.rm"    // branch -d|-D NAME...
	GitBranchConfig = "branch.up"    // branch -u|--unset-upstream
	GitTagNew       = "tag.new"      // tag NAME [REV]
	GitTagDelete    = "tag.rm"       // tag -d NAME
	GitWorktreeAdd  = "worktree.add" // worktree add PATH ...
	GitWorktreeRm   = "worktree.rm"  // worktree remove PATH
	GitWorktreePrn  = "worktree.prune"
	GitFetch        = "fetch"
	GitPull         = "pull"
	GitPush         = "push"
	GitPushDelete   = "push.rm"
	GitTree         = "tree" // any other command that moves HEAD, the index or the files of its folder
)

// GitCmd is one classified git command.
type GitCmd struct {
	Dir  string // -C
	Verb string
	// New is true when switch -c or worktree add -b creates Branch.
	New     bool
	Sub     string
	Op      string
	Effect  Effect
	Summary string
	Details []Detail
	// Branch is the branch the command creates, switches to, renames to or pushes; From the rename source
	// or the start point; Path the worktree path; Remote the remote; Names the branches or tags deleted.
	Branch, From, Path, Remote string
	Names                      []string
	// preVerb counts the argv elements before the verb (git, -C DIR, pager flags); flags records how the parse
	// read each flag element, for the card's command view.
	preVerb int
	flags   map[string]gitFlagRec
	// Argv is what Kira runs after `git` and `--no-pager`: the verb and its arguments, without -C.
	Argv []string
}

// Tree reports whether the command touches HEAD, the index or the files of the folder it runs in.
func (g GitCmd) Tree() bool { return g.Op == GitTree || g.Op == GitSwitch || g.Op == GitPull }

// gitFlagRec is one flag element as parsed: its canonical name and whether it took the next element.
type gitFlagRec struct {
	Canon string
	// Next: the value is the next element; Attached: it is part of this one (--x=v, -mfoo).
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
	return gitRefuse("git %s rewrites history; history on a branch is never rewritten", what)
}

// gitFlags is one verb's flag table: aliases map to a canonical name; repeat names the flags that may repeat.
type gitFlags struct {
	bools, vals map[string]string
	repeat      map[string]bool
	groups      []gitGroup // declaration order, for the grammar text
}

// gitGroup is one flag of a table: its aliases and whether it takes a value.
type gitGroup struct {
	canon string
	names []string
	val   bool
}

// gf builds a table from "--long/-s" groups; a trailing + marks a flag that may repeat.
func gf(bools, vals string) gitFlags {
	t := gitFlags{bools: map[string]string{}, vals: map[string]string{}, repeat: map[string]bool{}}
	for dst, src := range map[*map[string]string]string{&t.bools: bools, &t.vals: vals} {
		for _, grp := range strings.Fields(src) {
			rep := strings.HasSuffix(grp, "+")
			names := strings.Split(strings.TrimSuffix(grp, "+"), "/")
			canon := strings.TrimLeft(names[0], "-")
			t.repeat[canon] = rep
			t.groups = append(t.groups, gitGroup{canon, names, dst == &t.vals})
			for _, n := range names {
				(*dst)[n] = canon
			}
		}
	}
	return t
}

// gitArgs is a verb's arguments split by its flag table.
type gitArgs struct {
	pos, after []string
	f          map[string][]string
}

func (a gitArgs) has(n string) bool { _, ok := a.f[n]; return ok }

// hasAny reports whether any of names is set.
func (a gitArgs) hasAny(names ...string) bool { return slices.ContainsFunc(names, a.has) }

func (a gitArgs) val(n string) string {
	if v := a.f[n]; len(v) > 0 {
		return v[len(v)-1]
	}
	return ""
}

// splitHint spells a short cluster or attached value (`-fdx`, `-mfix`) as separate words; empty when it is not one.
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
		if c, ok := t.bools[s]; ok {
			if err := take(s, c); err != nil {
				return a, err
			}
			a.f[c] = append(a.f[c], "")
			g.record(s, c, false, false)
			continue
		}
		name, val, hasVal := s, "", false
		if strings.HasPrefix(s, "--") {
			name, val, hasVal = strings.Cut(s, "=")
		}
		if c, ok := t.vals[name]; ok {
			if err := take(name, c); err != nil {
				return a, err
			}
			if !hasVal {
				if i+1 >= len(args) {
					return a, gitRefuse("git %s: %s needs a value", verb, name)
				}
				i++
				val = args[i]
				g.record(s, c, true, false)
			} else {
				g.record(s, c, false, true)
			}
			a.f[c] = append(a.f[c], val)
			continue
		}
		if hint := t.splitHint(s); hint != "" {
			return a, gitRefuse("git %s: %q: write each flag as its own word (%s)", verb, s, hint)
		}
		return a, gitRefuse("git %s: option %s is not supported; see the git grammar in the exec tool", verb, s)
	}
	return a, nil
}

// gitVerbFlags is every flag a git verb accepts, keyed by verb key ("commit", "worktree add"). A flag not in
// its verb's table is refused; the grammar the agent sees is built from the same entries.
var gitVerbFlags = map[string]gitFlags{
	"status":      gf("--short/-s --branch/-b --porcelain", ""),
	"diff":        gf("--stat --name-only --cached/--staged --word-diff", "--unified/-U"),
	"log":         gf("--oneline --stat --patch/-p --graph --first-parent", "--max-count/-n --since --author --grep --format"),
	"show":        gf("--stat --name-only", "--format"),
	"grep":        gf("--line-number/-n --ignore-case/-i --files-with-matches/-l --word-regexp/-w", "-e+"),
	"rev-parse":   gf("--abbrev-ref --show-toplevel --short", ""),
	"merge-base":  gf("", ""),
	"ls-files":    gf("--modified/-m --others/-o --exclude-standard", ""),
	"ls-tree":     gf("-r --name-only", ""),
	"describe":    gf("--tags --always", ""),
	"rev-list":    gf("--count", "--max-count/-n"),
	"shortlog":    gf("--summary/-s --numbered/-n", ""),
	"blame":       gf("", "-L"),
	"add":         gf("--all/-A --update/-u", ""),
	"rm":          gf("-r/--recursive --cached", ""),
	"mv":          gf("", ""),
	"restore":     gf("--staged", "--source/-s"),
	"commit":      gf("--all/-a", "--message/-m+"),
	"switch":      gf("", "--create/-c"),
	"checkout":    gf("", "-b"),
	"merge":       gf("--no-ff --squash --ff-only --abort", ""),
	"cherry-pick": gf("--abort --continue", ""),
	"revert":      gf("--abort --continue --no-edit", ""),
	"branch": gf("--all/-a --remotes/-r --verbose/-v --show-current --move/-m --delete/-d -D --unset-upstream --no-merged",
		"--set-upstream-to/-u --contains --merged"),
	"tag":             gf("--list/-l --delete/-d --annotate/-a", "--message/-m --contains --merged"),
	"worktree list":   gf("--porcelain --verbose/-v", ""),
	"worktree add":    gf("", "-b"),
	"worktree prune":  gf("--dry-run/-n --verbose/-v", ""),
	"worktree remove": gf("--force/-f", ""),
	"stash push":      gf("--include-untracked/-u", "--message/-m"),
	"stash list":      gf("", ""),
	"stash show":      gf("--stat --patch/-p", ""),
	"stash apply":     gf("", ""),
	"stash pop":       gf("", ""),
	"stash drop":      gf("", ""),
	"stash branch":    gf("", ""),
	"clean":           gf("--force/-f -d -x --dry-run/-n", ""),
	"fetch":           gf("--all --tags --prune/-p", ""),
	"pull":            gf("--ff-only", ""),
	"push":            gf("--set-upstream/-u --delete/-d", ""),
}

// gitReadArgs is the positional text of each read verb in the grammar.
var gitReadArgs = map[string]string{
	"status": "", "diff": "[REV] [-- PATH...]", "log": "[REV] [-- PATH...]", "show": "REV [-- PATH...]",
	"grep": "PATTERN [-- PATH...]", "rev-parse": "REV", "merge-base": "REV REV", "ls-files": "", "ls-tree": "REV [PATH]",
	"describe": "[REV]", "rev-list": "REV", "shortlog": "[REV]", "blame": "PATH",
}

// gitReadEntries is one Verb per plain read verb, so each lists its own flags.
func gitReadEntries() []Verb {
	out := make([]Verb, 0, len(gitReadVerbs))
	for _, v := range gitReadVerbs {
		out = append(out, Verb{Names: []string{v}, Effect: Read, Args: gitReadArgs[v], Max: -1})
	}
	return out
}

var gitReadVerbs = []string{"status", "diff", "log", "show", "blame", "grep", "rev-parse", "merge-base", "ls-files", "ls-tree", "describe", "rev-list", "shortlog"}

var gitRenderer = Renderer{
	Binary: "git",
	Global: []string{"dir"},
	Flags:  []Flag{{Long: "dir", Short: "C", Meta: "DIR"}},
	Verbs: slices.Concat(gitReadEntries(), []Verb{
		{Names: []string{"branch"}, Effect: Read, Args: "[NAME]", Max: -1},
		{Names: []string{"tag"}, Effect: Read, Max: -1},
		{Names: []string{"worktree"}, Subs: []string{"list"}, Effect: Read, Max: -1},
		{Names: []string{"remote"}, Effect: Read, Args: "[-v] | show NAME", Max: -1},
		{Names: []string{"stash"}, Subs: []string{"list", "show"}, Effect: Read, Max: -1},
		{Names: []string{"add"}, PathArgs: true, Effect: Write, Args: "PATH...", Max: -1},
		{Names: []string{"rm"}, PathArgs: true, Effect: Write, Args: "PATH...", Max: -1},
		{Names: []string{"mv"}, PathArgs: true, Effect: Write, Args: "SRC DST", Max: -1},
		{Names: []string{"restore"}, PathArgs: true, Effect: Write, Args: "PATH...", Max: -1},
		{Names: []string{"commit"}, Effect: Write, Max: -1},
		{Names: []string{"switch"}, Effect: Write, Args: "BRANCH", Max: -1},
		{Names: []string{"checkout"}, Effect: Write, Args: "BRANCH | -- PATH...", Max: -1},
		{Names: []string{"merge"}, Effect: Write, Args: "REV", Max: -1},
		{Names: []string{"cherry-pick"}, Effect: Write, Args: "REV...", Max: -1},
		{Names: []string{"revert"}, Effect: Write, Args: "REV...", Max: -1},
		{Names: []string{"stash"}, Subs: []string{"push", "apply", "pop", "branch"}, Effect: Write, Args: "[STASH|NEW]", Max: -1},
		{Names: []string{"branch"}, Effect: Write, Args: "NEW [START] | -m [OLD] NEW | -u UP", Max: -1},
		{Names: []string{"tag"}, Effect: Write, Args: "NAME [REV]", Max: -1},
		{Names: []string{"worktree"}, Subs: []string{"add", "prune"}, PathArgs: true, Effect: Write, Args: "PATH [START]", Max: -1},
		{Names: []string{"fetch"}, Effect: Write, Args: "[REMOTE [REFSPEC]]", Max: -1},
		{Names: []string{"pull"}, Effect: Write, Args: "[REMOTE [BRANCH]]", Max: -1},
		{Names: []string{"branch"}, Effect: Destructive, Args: "NAME...", Max: -1},
		{Names: []string{"tag"}, Effect: Destructive, Args: "NAME", Max: -1},
		{Names: []string{"push"}, Effect: Destructive, Args: "REMOTE BRANCH", Max: -1},
		{Names: []string{"stash"}, Subs: []string{"drop", "clear"}, Effect: Destructive, Max: -1},
		{Names: []string{"worktree"}, Subs: []string{"remove"}, PathArgs: true, Effect: Destructive, Args: "PATH", Max: -1},
		{Names: []string{"clean"}, Effect: Destructive, Args: "[PATH...]", Max: -1},
	}),
	Notes:        gitNotes,
	OutsideNotes: gitOutsideNotes,
	Note:         "Never rewrites history: no reset, rebase, amend, force push, branch -f/-M. commit needs -m, pull needs --ff-only, clean needs -n or -f. No config or credential commands",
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
		Timeout:     2 * time.Minute,
	})
}

// GitReadVerb reports whether verb is a plain read verb of the git table.
func GitReadVerb(verb string) bool {
	for _, v := range gitReadVerbs {
		if v == verb {
			return true
		}
	}
	return false
}

func renderGit(argv []string, _ RenderCtx) (Result, error) {
	g, err := ParseGit(argv)
	if err != nil {
		return Result{}, err
	}
	return Result{Binary: "git", Verb: g.Verb, Effect: g.Effect, Summary: g.Summary, Details: g.Details, Argv: argv}, nil
}

// ParseGit classifies one git argv (argv[0] is git).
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
	if err := gitDispatch(&g, rest); err != nil {
		return g, err
	}
	if g.Argv == nil {
		g.Argv = append([]string{g.Verb}, rest...)
	}
	return g, nil
}

func gitDispatch(g *GitCmd, rest []string) error {
	switch v := g.Verb; v {
	case "config", "credential", "credential-store", "credential-cache", "credential-manager", "credential-osxkeychain", "credential-manager-core":
		return credential("git", "git "+v)
	case "reset", "rebase", "filter-branch", "filter-repo", "replace", "update-ref", "prune", "notes", "gc", "symbolic-ref", "pack-refs", "fast-import":
		return gitHistory(v)
	case "reflog":
		if len(rest) > 0 && (rest[0] == "expire" || rest[0] == "delete") {
			return gitHistory("reflog " + rest[0])
		}
		return gitRefuse("git reflog is not supported; use git log")
	case "status", "diff", "log", "show", "blame", "grep", "rev-parse", "merge-base", "ls-files", "ls-tree", "describe", "rev-list", "shortlog":
		return gitReadGeneric(g, rest)
	case "add":
		return gitAdd(g, rest)
	case "rm":
		return gitRm(g, rest)
	case "mv":
		return gitMv(g, rest)
	case "restore":
		return gitRestore(g, rest)
	case "commit":
		return gitCommit(g, rest)
	case "switch", "checkout":
		return gitSwitch(g, rest)
	case "merge":
		return gitMerge(g, rest)
	case "cherry-pick", "revert":
		return gitPick(g, rest)
	case "branch":
		return gitBranch(g, rest)
	case "tag":
		return gitTag(g, rest)
	case "worktree":
		return gitWorktree(g, rest)
	case "remote":
		return gitRemote(g, rest)
	case "stash":
		return gitStash(g, rest)
	case "clean":
		return gitClean(g, rest)
	case "fetch", "pull", "push":
		return gitRemoteOp(g, rest)
	}
	return gitRefuse("git subcommand %q is not supported. Supported: %s", g.Verb, GrammarLine("git"))
}

func (g *GitCmd) set(op string, e Effect, summary string) {
	g.Op, g.Effect, g.Summary = op, e, summary
}

func (g *GitCmd) detail(label, value string) { g.Details = append(g.Details, Detail{label, value}) }

// gitName checks what names a branch, tag or remote.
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

func gitReadGeneric(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags[g.Verb].parse(g, g.Verb, rest)
	if err != nil {
		return err
	}
	if l := a.val("L"); l != "" && !reGitLines.MatchString(l) {
		return gitRefuse("git blame -L takes N,M, got %q", l)
	}
	g.set(GitRead, Read, "Run git "+g.Verb)
	return nil
}

func gitAdd(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["add"].parse(g, "add", rest)
	if err != nil {
		return err
	}
	paths := slices.Concat(a.pos, a.after)
	if len(paths) == 0 && !a.has("all") && !a.has("update") {
		return gitRefuse("git add needs a path, -A or -u")
	}
	g.set(GitTree, Write, "Stage changes")
	if len(paths) > 0 {
		g.detail("Paths", strings.Join(paths, " "))
	}
	return nil
}

func gitRm(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["rm"].parse(g, "rm", rest)
	if err != nil {
		return err
	}
	paths := slices.Concat(a.pos, a.after)
	if len(paths) == 0 {
		return gitRefuse("git rm needs a path")
	}
	g.set(GitTree, Write, "Remove from the repository: "+strings.Join(paths, " "))
	return nil
}

func gitMv(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["mv"].parse(g, "mv", rest)
	if err != nil {
		return err
	}
	paths := slices.Concat(a.pos, a.after)
	if len(paths) < 2 {
		return gitRefuse("git mv needs a source and a destination")
	}
	g.set(GitTree, Write, "Move "+strings.Join(paths[:len(paths)-1], " ")+" to "+paths[len(paths)-1])
	return nil
}

func gitRestore(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["restore"].parse(g, "restore", rest)
	if err != nil {
		return err
	}
	if s := a.val("source"); s != "" {
		if err := gitRev(s); err != nil {
			return err
		}
	}
	paths := slices.Concat(a.pos, a.after)
	if len(paths) == 0 {
		return gitRefuse("git restore needs a path")
	}
	g.set(GitTree, Write, "Restore "+strings.Join(paths, " "))
	return nil
}

func gitCommit(g *GitCmd, rest []string) error {
	for _, r := range rest {
		if r == "--amend" || strings.HasPrefix(r, "--fixup") || strings.HasPrefix(r, "--squash") {
			return gitHistory("commit " + strings.SplitN(r, "=", 2)[0])
		}
	}
	a, err := gitVerbFlags["commit"].parse(g, "commit", rest)
	if err != nil {
		return err
	}
	if len(a.pos)+len(a.after) > 0 {
		return gitRefuse("git commit takes no paths; stage them with git add")
	}
	if !a.has("message") {
		return gitRefuse("git commit needs -m MESSAGE")
	}
	g.set(GitTree, Write, "Commit: "+firstLine(a.val("message")))
	return nil
}

func firstLine(s string) string {
	s, _, _ = strings.Cut(s, "\n")
	if r := []rune(s); len(r) > 100 {
		return string(r[:100]) + "..."
	}
	return s
}

func gitSwitch(g *GitCmd, rest []string) error {
	v := g.Verb
	flag, canon := "-c", "create"
	if v == "checkout" {
		flag, canon = "-b", "b"
	}
	for _, r := range rest {
		switch r {
		case "-C", "-B", "--force-create":
			return gitHistory(v + " " + r)
		case "-f", "--force", "--discard-changes", "--orphan", "--detach", "-d", "--merge", "-m":
			return gitRefuse("git %s %s is not supported", v, r)
		}
	}
	a, err := gitVerbFlags[v].parse(g, v, rest)
	if err != nil {
		return err
	}
	newName := a.val(canon)
	switch {
	case v == "checkout" && containsStr(rest, "--"):
		if len(a.pos) > 0 || len(a.after) == 0 || newName != "" {
			return gitRefuse("git checkout -- takes paths only; use git restore --source REV PATH for another revision")
		}
		g.set(GitTree, Write, "Discard changes to "+strings.Join(a.after, " "))
		return nil
	case len(a.after) > 0:
		return gitRefuse("git switch takes no paths")
	case newName != "":
		if err := gitName("branch", newName); err != nil {
			return err
		}
		if len(a.pos) > 1 {
			return gitRefuse("git %s %s takes one start point", v, flag)
		}
		g.Branch, g.New = newName, true
		g.set(GitSwitch, Write, "Create branch "+newName)
		if len(a.pos) == 1 {
			if err := gitRev(a.pos[0]); err != nil {
				return err
			}
			g.From = a.pos[0]
			g.Summary += " from " + a.pos[0]
		}
		return nil
	case len(a.pos) == 1:
		if err := gitName("branch", a.pos[0]); err != nil {
			return err
		}
		g.Branch = a.pos[0]
		g.set(GitSwitch, Write, "Switch to branch "+a.pos[0])
		return nil
	}
	return gitRefuse("git %s needs one branch, or %s NEW [START]", v, flag)
}

func containsStr(s []string, x string) bool {
	for _, v := range s {
		if v == x {
			return true
		}
	}
	return false
}

func gitMerge(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["merge"].parse(g, "merge", rest)
	if err != nil {
		return err
	}
	switch {
	case a.has("abort"):
		if len(a.pos) > 0 {
			return gitRefuse("git merge --abort takes no revision")
		}
		g.set(GitTree, Write, "Merge: abort")
		return nil
	case len(a.pos) == 0 || len(a.after) > 0:
		return gitRefuse("git merge needs a branch or revision to merge")
	}
	for _, r := range a.pos {
		if err := gitRev(r); err != nil {
			return err
		}
	}
	g.set(GitTree, Write, "Merge "+strings.Join(a.pos, " ")+" into the current branch")
	g.Argv = append([]string{"merge", "--no-edit"}, rest...)
	return nil
}

func gitPick(g *GitCmd, rest []string) error {
	v := g.Verb
	a, err := gitVerbFlags[v].parse(g, v, rest)
	if err != nil {
		return err
	}
	if a.has("continue") || a.has("abort") {
		g.set(GitTree, Write, capitalize(v)+": continue or abort")
		g.Argv = append([]string{v}, rest...)
		return nil
	}
	if len(a.pos) == 0 || len(a.after) > 0 {
		return gitRefuse("git %s needs a revision", v)
	}
	for _, r := range a.pos {
		if err := gitRev(r); err != nil {
			return err
		}
	}
	g.set(GitTree, Write, capitalize(v)+" "+strings.Join(a.pos, " "))
	if v == "revert" && !a.has("no-edit") {
		g.Argv = append([]string{v, "--no-edit"}, rest...)
	}
	return nil
}

func gitBranch(g *GitCmd, rest []string) error {
	for _, r := range rest {
		if r == "-f" || r == "--force" || r == "-M" || r == "-C" || r == "-c" || r == "--copy" {
			return gitHistory("branch " + r)
		}
	}
	a, err := gitVerbFlags["branch"].parse(g, "branch", rest)
	if err != nil {
		return err
	}
	for _, n := range []string{"contains", "merged"} {
		if a.has(n) {
			if err := gitRev(a.val(n)); err != nil {
				return err
			}
		}
	}
	switch {
	case a.has("D") || a.has("delete"):
		return gitBranchDelete(g, a)
	case a.has("move"):
		return gitBranchMove(g, a)
	case a.has("set-upstream-to") || a.has("unset-upstream"):
		return gitBranchUpstream(g, a)
	case len(a.pos) == 0 || a.hasAny("show-current", "all", "remotes", "contains", "merged", "no-merged", "verbose"):
		return gitBranchList(g, a)
	}
	return gitBranchNew(g, a)
}

// gitNames validates every name of kind.
func gitNames(kind string, names []string) error {
	for _, n := range names {
		if err := gitName(kind, n); err != nil {
			return err
		}
	}
	return nil
}

func gitBranchDelete(g *GitCmd, a gitArgs) error {
	pos := a.pos
	if len(pos) == 0 || a.has("move") {
		return gitRefuse("git branch -d needs branch names")
	}
	if err := gitNames("branch", pos); err != nil {
		return err
	}
	g.Names = pos
	g.set(GitBranchDelete, Destructive, "Delete branch "+strings.Join(pos, ", "))
	return nil
}

func gitBranchMove(g *GitCmd, a gitArgs) error {
	pos := a.pos
	if len(pos) < 1 || len(pos) > 2 {
		return gitRefuse("git branch -m takes [OLD] NEW")
	}
	if err := gitNames("branch", pos); err != nil {
		return err
	}
	g.Branch = pos[len(pos)-1]
	if len(pos) == 2 {
		g.From = pos[0]
	}
	g.set(GitBranchRename, Write, "Rename branch "+cmpStr(g.From, "current")+" to "+g.Branch)
	return nil
}

func gitBranchUpstream(g *GitCmd, a gitArgs) error {
	if a.has("set-upstream-to") {
		if err := gitRev(a.val("set-upstream-to")); err != nil {
			return err
		}
	}
	if len(a.pos) > 1 {
		return gitRefuse("git branch -u takes at most one branch")
	}
	if len(a.pos) == 1 {
		g.Branch = a.pos[0]
	}
	g.set(GitBranchConfig, Write, "Set the upstream of "+cmpStr(g.Branch, "the current branch"))
	return nil
}

func gitBranchList(g *GitCmd, a gitArgs) error {
	if len(a.pos) > 0 && !a.hasAny("contains", "merged", "no-merged") {
		return gitRefuse("git branch with a list flag takes no name")
	}
	g.set(GitRead, Read, "List branches")
	return nil
}

func gitBranchNew(g *GitCmd, a gitArgs) error {
	pos := a.pos
	if len(pos) > 2 {
		return gitRefuse("git branch NEW takes at most a start point")
	}
	if err := gitName("branch", pos[0]); err != nil {
		return err
	}
	g.Branch = pos[0]
	g.set(GitBranchNew, Write, "Create branch "+pos[0])
	if len(pos) == 2 {
		if err := gitRev(pos[1]); err != nil {
			return err
		}
		g.From = pos[1]
		g.Summary += " from " + pos[1]
	}
	return nil
}

func cmpStr(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func gitTag(g *GitCmd, rest []string) error {
	for _, r := range rest {
		if r == "-f" || r == "--force" {
			return gitHistory("tag " + r)
		}
	}
	a, err := gitVerbFlags["tag"].parse(g, "tag", rest)
	if err != nil {
		return err
	}
	pos := a.pos
	switch {
	case a.has("delete"):
		if len(pos) == 0 {
			return gitRefuse("git tag -d needs a tag name")
		}
		for _, n := range pos {
			if err := gitName("tag", n); err != nil {
				return err
			}
		}
		g.Names = pos
		g.set(GitTagDelete, Destructive, "Delete tag "+strings.Join(pos, ", "))
		return nil
	case len(pos) == 0 || a.has("list") || a.has("contains") || a.has("merged"):
		g.set(GitRead, Read, "List tags")
		return nil
	}
	if len(pos) > 2 {
		return gitRefuse("git tag NAME takes at most a revision")
	}
	if err := gitName("tag", pos[0]); err != nil {
		return err
	}
	if (a.has("annotate") || a.has("message")) && !(a.has("annotate") && a.has("message")) {
		return gitRefuse("an annotated tag needs both -a and -m MESSAGE")
	}
	g.Branch = pos[0]
	g.set(GitTagNew, Write, "Create tag "+pos[0])
	if len(pos) == 2 {
		if err := gitRev(pos[1]); err != nil {
			return err
		}
		g.From = pos[1]
		g.Summary += " at " + pos[1]
	}
	return nil
}

func gitWorktree(g *GitCmd, rest []string) error {
	if len(rest) == 0 {
		return gitRefuse("git worktree needs list, add, prune or remove")
	}
	g.Sub, rest = rest[0], rest[1:]
	var err error
	switch g.Sub {
	case "list":
		if _, err = gitVerbFlags["worktree list"].parse(g, "worktree list", rest); err == nil {
			g.set(GitRead, Read, "List worktrees")
		}
	case "prune":
		if _, err = gitVerbFlags["worktree prune"].parse(g, "worktree prune", rest); err == nil {
			g.set(GitWorktreePrn, Write, "Prune worktree records")
		}
	case "add":
		err = gitWorktreeAdd(g, rest)
	case "remove":
		err = gitWorktreeRemove(g, rest)
	default:
		err = gitRefuse("git worktree %s is not supported", g.Sub)
	}
	if err != nil {
		return err
	}
	g.Argv = append([]string{"worktree", g.Sub}, rest...)
	return nil
}

func gitWorktreeAdd(g *GitCmd, rest []string) error {
	for _, r := range rest {
		if r == "-B" || r == "--force" || r == "-f" || r == "--detach" || r == "--orphan" {
			return gitRefuse("git worktree add %s is not supported", r)
		}
	}
	a, err := gitVerbFlags["worktree add"].parse(g, "worktree add", rest)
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
	g.set(GitWorktreeAdd, Write, "Add worktree "+g.Path)
	if g.Branch != "" && a.has("b") {
		g.Summary += " on new branch " + g.Branch
	}
	if g.From != "" {
		g.Summary += " from " + g.From
	}
	g.detail("Path", g.Path)
	return nil
}

func gitWorktreeRemove(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["worktree remove"].parse(g, "worktree remove", rest)
	if err != nil {
		return err
	}
	if len(a.pos) != 1 || len(a.after) > 0 {
		return gitRefuse("git worktree remove takes one path")
	}
	g.Path = a.pos[0]
	g.set(GitWorktreeRm, Destructive, "Remove worktree "+g.Path)
	g.detail("Path", g.Path)
	return nil
}

func gitRemote(g *GitCmd, rest []string) error {
	if len(rest) == 0 || (len(rest) == 1 && (rest[0] == "-v" || rest[0] == "--verbose")) {
		g.set(GitRead, Read, "List remotes")
		return nil
	}
	if rest[0] == "show" && len(rest) == 2 && reGitName.MatchString(rest[1]) {
		g.Sub = "show"
		g.set(GitRead, Read, "Show remote "+rest[1])
		return nil
	}
	return gitRefuse("git remote supports -v and show NAME only; remote URLs can hold credentials")
}

func gitStash(g *GitCmd, rest []string) error {
	sub := "push"
	if len(rest) > 0 && !strings.HasPrefix(rest[0], "-") {
		sub, rest = rest[0], rest[1:]
	}
	g.Sub = sub
	switch sub {
	case "list", "show":
		if _, err := gitVerbFlags["stash "+sub].parse(g, "stash "+sub, rest); err != nil {
			return err
		}
		g.set(GitRead, Read, "Show stashes")
	case "push":
		if _, err := gitVerbFlags["stash push"].parse(g, "stash push", rest); err != nil {
			return err
		}
		g.set(GitTree, Write, "Stash changes")
	case "apply", "pop", "drop":
		a, err := gitVerbFlags["stash "+sub].parse(g, "stash "+sub, rest)
		if err != nil {
			return err
		}
		if len(a.pos) > 1 || len(a.after) > 0 || (len(a.pos) == 1 && !regexp.MustCompile(`^(stash@\{\d{1,3}\}|\d{1,3})$`).MatchString(a.pos[0])) {
			return gitRefuse("git stash %s takes one stash@{N}", sub)
		}
		if sub == "drop" {
			g.set(GitTree, Destructive, "Drop a stash")
		} else {
			g.set(GitTree, Write, capitalize(sub)+" a stash")
		}
	case "branch":
		a, err := gitVerbFlags["stash branch"].parse(g, "stash branch", rest)
		if err != nil {
			return err
		}
		if len(a.pos) < 1 || len(a.pos) > 2 {
			return gitRefuse("git stash branch takes NEW [stash@{N}]")
		}
		if err := gitName("branch", a.pos[0]); err != nil {
			return err
		}
		g.Branch = a.pos[0]
		g.set(GitSwitch, Write, "Create branch "+a.pos[0]+" from a stash")
	case "clear":
		if len(rest) > 0 {
			return gitRefuse("git stash clear takes no arguments")
		}
		g.set(GitTree, Destructive, "Clear all stashes")
	default:
		return gitRefuse("git stash %s is not supported", sub)
	}
	g.Argv = append([]string{"stash", sub}, rest...)
	return nil
}

func gitClean(g *GitCmd, rest []string) error {
	a, err := gitVerbFlags["clean"].parse(g, "clean", rest)
	if err != nil {
		return err
	}
	switch {
	case a.has("dry-run"):
		g.set(GitRead, Read, "Preview git clean")
	case a.has("force"):
		g.set(GitTree, Destructive, "Delete untracked files")
	default:
		return gitRefuse("git clean needs -n to preview or -f to delete")
	}
	if len(a.pos)+len(a.after) > 0 {
		g.detail("Paths", strings.Join(append(a.pos, a.after...), " "))
	}
	return nil
}

func gitRemoteOp(g *GitCmd, rest []string) error {
	v := g.Verb
	if err := gitRemoteGuard(v, rest); err != nil {
		return err
	}
	var err error
	switch v {
	case "fetch":
		err = gitFetch(g, rest)
	case "pull":
		err = gitPull(g, rest)
	case "push":
		err = gitPush(g, rest)
	}
	if err != nil {
		return err
	}
	g.detail("Remote", cmpStr(g.Remote, "default"))
	return nil
}

// gitRemoteGuard refuses history-rewriting flags and refspecs before any parsing.
func gitRemoteGuard(v string, rest []string) error {
	for _, r := range rest {
		switch {
		case r == "-f" || r == "--force" || strings.HasPrefix(r, "--force-with-lease") || strings.HasPrefix(r, "--force-if-includes"):
			if v == "fetch" && r == "-f" {
				return gitRefuse("git fetch -f is not supported")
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
	g.set(GitFetch, Write, "Fetch "+cmpStr(g.Remote, "the default remote"))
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
	g.set(GitPull, Write, "Pull "+cmpStr(g.Remote, "the upstream")+" (fast-forward only)")
	return nil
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
	if a.has("delete") {
		if strings.Contains(ref, ":") {
			return gitRefuse("git push --delete takes a bare branch name")
		}
		g.Branch = ref
		g.set(GitPushDelete, Destructive, "Delete "+ref+" on "+g.Remote)
		return nil
	}
	src, dst, _ := strings.Cut(ref, ":")
	g.Branch = src
	g.From = cmpStr(dst, src)
	g.set(GitPush, Destructive, "Push "+src+" to "+g.Remote)
	if dst != "" && dst != src {
		g.Summary += " as " + dst
	}
	return nil
}

// gitMeta names the value of a value flag in the grammar; the default is VAL.
var gitMeta = map[string]string{
	"message": "MSG", "max-count": "N", "since": "DATE", "author": "A", "grep": "P", "format": "FMT", "unified": "N",
	"L": "N,M", "create": "B", "b": "B", "source": "REV", "e": "P", "contains": "REV", "merged": "REV", "set-upstream-to": "UP",
}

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
		if g.val {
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
