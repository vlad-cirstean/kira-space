package execcmd

import (
	"fmt"
	"regexp"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// git.go: auth git in exec (fetch, pull, push, clone, ls-remote, remote show); a hand-written
// classifier, since a verb's effect depends on its flags (push --delete). Flags pass through
// except those that run a program or name a URL outside the repo's remotes. Local git runs in
// Bash; Kira follows.

var (
	reGitRev  = regexp.MustCompile(`^[A-Za-z0-9_@][A-Za-z0-9._/@^~{}:+*-]*$`)
	reGitName = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9._/-]*$`)
	reGitPush = regexp.MustCompile(`^\+?[A-Za-z0-9_][A-Za-z0-9._/-]*(:[A-Za-z0-9_][A-Za-z0-9._/-]*)?$`)
)

// GitOp names the shape of one classified git command; ade gates and reconciles by it.
const (
	GitRead       = door.GitOpRead
	GitFetch      = door.GitOpFetch
	GitPull       = door.GitOpPull
	GitPush       = door.GitOpPush
	GitPushDelete = door.GitOpPushDelete
	GitClone      = door.GitOpClone
)

// GitCmd is one classified git command.
type GitCmd struct {
	Dir    string // -C
	Verb   string
	Sub    string
	Op     string
	Effect Effect
	// Branch is the branch pulled or pushed; From the push destination.
	Branch, From, Path, Remote string
	// URL and Target are a clone's source and its rule target (host/owner/repo); Path is the NAME.
	URL, Target string
	// Lease is a push with --force-with-lease; PlusRef a push or fetch refspec that starts with +.
	Lease, PlusRef bool
	// Flags are the flag elements as written, in order; clone passes them to git.
	Flags []string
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

// gitFlag is one allowed flag of an exec git verb: its canonical name and spellings, long first.
// Attached marks `--x[=V]`, a value attached with `=` or none.
type gitFlag struct {
	canon    string
	names    []string
	attached bool
}

// gitVerbFlags are the known flags of exec git: each verb key maps to the flags the card labels by
// canonical name. Other flags pass per gitFlagSpecs unless gitDeniedFlags names them.
var gitVerbFlags = map[string][]gitFlag{
	"ls-remote": {{"heads", []string{"--heads"}, false}, {"tags", []string{"--tags"}, false}},
	"fetch": {
		{"all", []string{"--all"}, false}, {"tags", []string{"--tags"}, false},
		{"prune", []string{"--prune", "-p"}, false}, {"force", []string{"--force", "-f"}, false},
	},
	"pull": {{"ff-only", []string{"--ff-only"}, false}},
	"push": {
		{"set-upstream", []string{"--set-upstream", "-u"}, false},
		{"delete", []string{"--delete", "-d"}, false},
		{"force-with-lease", []string{"--force-with-lease"}, true},
		{"force", []string{"--force", "-f"}, false},
	},
	"clone": nil,
}

// gitDeniedFlags are flags no verb may carry: each runs a program Kira spawns outside the sandbox
// or names a URL instead of a configured remote. "*" holds the ones every verb refuses; short holds
// single-letter flags.
var gitDeniedFlags = map[string]struct{ long, short string }{
	"*":         {long: "upload-pack receive-pack exec repo config"},
	"clone":     {long: "template separate-git-dir reference reference-if-able bundle-uri", short: "cu"},
	"ls-remote": {short: "u"},
	// A submodule's config and hooks are agent-written, and its fetch or push runs outside the
	// sandbox; only the --no- form passes.
	// --multiple reads every positional as a remote, which the configured-remote check never sees.
	"fetch": {long: "recurse-submodules multiple", short: "m"},
	"pull":  {long: "recurse-submodules"},
	"push":  {long: "recurse-submodules"},
}

// gitFlagSpec lists one verb's flags by how git reads them. Kira and git must split argv the same
// way, so a flag outside the lists is refused unless its value is attached (`--x=v`): a value
// flag given a separate argument would otherwise shift the positionals Kira checks.
type gitFlagSpec struct{ boolLong, valLong, boolShort, valShort string }

var gitFlagSpecs = map[string]gitFlagSpec{
	"ls-remote": {
		boolLong: "heads tags refs quiet get-url symref exit-code", valLong: "sort server-option",
		boolShort: "htq", valShort: "o",
	},
	"fetch": {
		boolLong: "all append atomic dry-run force keep multiple prune prune-tags progress quiet tags verbose unshallow " +
			"update-shallow update-head-ok set-upstream auto-gc auto-maintenance write-fetch-head recurse-submodules " +
			"show-forced-updates ipv4 ipv6 stdin refetch",
		valLong:   "depth deepen shallow-since shallow-exclude jobs server-option refmap negotiation-tip filter",
		boolShort: "afpkmnqvtu46", valShort: "oj",
	},
	"pull": {
		boolLong: "rebase ff ff-only squash commit edit autostash verify-signatures verify stat summary log all append atomic " +
			"dry-run force keep prune progress quiet tags verbose unshallow update-shallow set-upstream recurse-submodules " +
			"gpg-sign signoff ipv4 ipv6 show-forced-updates allow-unrelated-histories",
		valLong:   "strategy strategy-option depth deepen shallow-since shallow-exclude jobs server-option refmap negotiation-tip cleanup",
		boolShort: "ersvqfpanktu46", valShort: "sXj",
	},
	"push": {
		boolLong: "all branches mirror prune delete tags follow-tags dry-run porcelain force force-with-lease force-if-includes " +
			"set-upstream thin atomic verify progress quiet verbose ipv4 ipv6 signed",
		valLong:   "push-option recurse-submodules",
		boolShort: "nfduvq46", valShort: "o",
	},
	"clone": {
		boolLong: "bare mirror no-checkout single-branch tags shallow-submodules recurse-submodules quiet verbose progress local " +
			"no-hardlinks shared sparse dissociate ipv4 ipv6 remote-submodules reject-shallow also-filter-submodules",
		valLong:   "depth branch origin jobs filter shallow-since shallow-exclude server-option revision",
		boolShort: "lsnqv46", valShort: "boj",
	},
}

// gitStrategies are the merge strategies git builds in; any other name runs git-merge-NAME from
// PATH.
var gitStrategies = []string{"ort", "recursive", "resolve", "octopus", "ours", "subtree"}

// gitStrategyCheck refuses a pull strategy flag s whose value, attached or the first of rest, is no
// builtin strategy.
func gitStrategyCheck(verb, s string, rest []string) error {
	v, attached, ok := gitStrategyArg(verb, s)
	if !ok {
		return nil
	}
	if !attached {
		if len(rest) == 0 {
			return nil
		}
		v = rest[0]
	}
	if slices.Contains(gitStrategies, v) {
		return nil
	}
	return gitRefuse("git %s: merge strategy %q is not built in; git would run git-merge-%s from PATH", verb, v, v)
}

// gitStrategyArg reads flag element s of pull as a merge strategy: its attached value, and whether
// that value is attached (else it is the next argument). ok is false for any other flag. Git takes
// unique abbreviations, so any prefix of --strategy counts; --strategy-option and -X are not
// strategies.
func gitStrategyArg(verb, s string) (val string, attached, ok bool) {
	if verb != "pull" {
		return "", false, false
	}
	if long, isLong := strings.CutPrefix(s, "--"); isLong {
		name, v, hasVal := strings.Cut(long, "=")
		if name == "" || name == "strategy-option" || len(name) > len("strategy") || name != "strategy"[:len(name)] {
			return "", false, false
		}
		return v, hasVal, true
	}
	for i, r := range s[1:] {
		switch {
		case r == 's':
			rest := s[i+2:]
			return rest, rest != "", true
		case r == 'r':
			return "", false, false
		case strings.ContainsRune(gitFlagSpecs[verb].valShort, r):
			return "", false, false
		}
	}
	return "", false, false
}

// gitFlagValue classifies flag element s of verb: 0 when it stands alone or carries its value
// attached, 1 when git reads the next argument as its value, -1 when Kira cannot tell which.
func gitFlagValue(verb, s string) int {
	sp := gitFlagSpecs[verb]
	has := func(list, n string) bool { return slices.Contains(strings.Fields(list), n) }
	if long, ok := strings.CutPrefix(s, "--"); ok {
		name, _, attached := strings.Cut(long, "=")
		bare := strings.TrimPrefix(name, "no-")
		switch {
		case attached:
			return 0
		case has(sp.valLong, name):
			return 1
		case has(sp.boolLong, name):
			return 0
		// Git reads every --no-X without a value, so a negation never consumes the next argument.
		case bare != name && (has(sp.valLong, bare) || has(sp.boolLong, bare)):
			return 0
		}
		if _, known := gitKnown(verb, s); known {
			return 0
		}
		return -1
	}
	for i, r := range s[1:] {
		switch {
		// Pull's -r takes an optional value, which git reads attached: the rest of the cluster.
		case verb == "pull" && r == 'r':
			return 0
		case strings.ContainsRune(sp.valShort, r):
			if i+2 < len(s) {
				return 0
			}
			return 1
		case !strings.ContainsRune(sp.boolShort, r):
			return -1
		}
	}
	return 0
}

// gitDenied reports whether flag element s is denied for verb. Git accepts unique abbreviations of
// long flags, so any prefix of a denied name counts; a short cluster is scanned up to the first
// letter that starts a value.
func gitDenied(verb, s string) bool {
	name, _, _ := strings.Cut(s, "=")
	for _, k := range []string{"*", verb} {
		d := gitDeniedFlags[k]
		if long, ok := strings.CutPrefix(name, "--"); ok {
			if long != "" && slices.ContainsFunc(strings.Fields(d.long), func(n string) bool { return strings.HasPrefix(n, long) }) {
				return true
			}
			continue
		}
		for _, r := range name[1:] {
			if strings.ContainsRune(d.short, r) {
				return true
			}
			if strings.ContainsRune(gitFlagSpecs[verb].valShort, r) {
				break
			}
		}
	}
	return false
}

// gitKnown resolves one flag name against the verb's known flags: exactly, or as a unique
// abbreviation of a long name.
func gitKnown(verb, name string) (gitFlag, bool) {
	flags := gitVerbFlags[verb]
	if i := slices.IndexFunc(flags, func(f gitFlag) bool { return slices.Contains(f.names, name) }); i >= 0 {
		return flags[i], true
	}
	if len(name) < 4 || !strings.HasPrefix(name, "--") {
		return gitFlag{}, false
	}
	var hit []gitFlag
	for _, f := range flags {
		if strings.HasPrefix(f.names[0], name) {
			hit = append(hit, f)
		}
	}
	if len(hit) == 1 {
		return hit[0], true
	}
	return gitFlag{}, false
}

// gitArgs are one verb's positionals and the known flags it carried, by canonical name.
type gitArgs struct {
	pos []string
	f   map[string]string
}

func (a gitArgs) has(n string) bool { _, ok := a.f[n]; return ok }

// negate resets the known flag a `--no-` form names, as git does.
func (a gitArgs) negate(verb, name string) {
	if f, ok := gitKnown(verb, name); ok {
		delete(a.f, f.canon)
	}
}

// gitValueDenied re-checks a flag's separate value: it is never a denied flag or a URL, so a
// misread that consumed such an argument still refuses.
func gitValueDenied(verb, v string) bool {
	return strings.Contains(v, "://") || (len(v) > 1 && v[0] == '-' && gitDenied(verb, v))
}

// parseFlags splits args into positionals and flags. A denied flag is refused; a known one is
// recorded by canonical name for the card and the classifier; a flag whose value is a separate
// argument takes it; one Kira cannot classify is refused.
func (g *GitCmd) parseFlags(verb string, args []string) (gitArgs, error) {
	a := gitArgs{f: map[string]string{}}
	afterDD := false
	for i := 0; i < len(args); i++ {
		s := args[i]
		switch {
		case strings.ContainsRune(s, 0):
			return a, gitRefuse("git %s: argument holds a NUL byte", verb)
		case afterDD || len(s) < 2 || s[0] != '-':
			a.pos = append(a.pos, s)
			continue
		case s == "--":
			afterDD = true
			continue
		case gitDenied(verb, s):
			return a, gitRefuse("git %s %s runs a program or names a URL outside the repo's remotes; Kira never passes it", verb, s)
		}
		g.Flags = append(g.Flags, s)
		if err := gitStrategyCheck(verb, s, args[i+1:]); err != nil {
			return a, err
		}
		switch gitFlagValue(verb, s) {
		case -1:
			return a, gitRefuse("git %s: option %s is not known: attach its value with =, as --depth=1", verb, s)
		case 1:
			if i+1 >= len(args) || strings.ContainsRune(args[i+1], 0) {
				return a, gitRefuse("git %s: option %s needs a value", verb, s)
			}
			i++
			if gitValueDenied(verb, args[i]) {
				return a, gitRefuse("git %s: value %q of %s runs a program or names a URL outside the repo's remotes; Kira never passes it", verb, args[i], s)
			}
			g.Flags = append(g.Flags, args[i])
			continue
		}
		name, val, hasVal := strings.Cut(s, "=")
		if neg, ok := strings.CutPrefix(name, "--no-"); ok && !hasVal {
			a.negate(verb, "--"+neg)
			continue
		}
		if f, ok := gitKnown(verb, name); ok && (!hasVal || f.attached) {
			if _, seen := a.f[f.canon]; seen {
				return a, gitRefuse("git %s: option %s given twice", verb, name)
			}
			a.f[f.canon] = val
			if g.flags == nil {
				g.flags = map[string]gitFlagRec{}
			}
			g.flags[s] = gitFlagRec{f.canon, hasVal}
			continue
		}
		for _, r := range gitCluster(verb, s) {
			a.f[r.canon] = ""
		}
	}
	return a, nil
}

// gitCluster lists the known flags inside a stuck short cluster (`-ud`), up to the first letter
// that starts a value.
func gitCluster(verb, s string) []gitFlag {
	if len(s) < 3 || s[1] == '-' || strings.Contains(s, "=") {
		return nil
	}
	var out []gitFlag
	for _, r := range s[1:] {
		if f, ok := gitKnown(verb, "-"+string(r)); ok && !f.attached {
			out = append(out, f)
		}
		if strings.ContainsRune(gitFlagSpecs[verb].valShort, r) {
			break
		}
	}
	return out
}

var gitRenderer = Renderer{
	Binary: "git",
	Global: []string{"dir"},
	Flags:  []Flag{{Long: "dir", Short: "C", Meta: "DIR", Field: FieldNone}},
	Verbs: []Verb{
		{Names: []string{"remote"}, Effect: Read, Args: "show NAME", Pos: []string{"args"}, Max: -1},
		{Names: []string{"ls-remote"}, Effect: Read, Args: "REMOTE [PATTERN]", Pos: []string{"remote", "pattern"}, Max: -1},
		{Names: []string{"fetch"}, Effect: Write, Args: "[REMOTE [REFSPEC]]", Pos: []string{"remote", "refspec"}, Max: -1},
		{Names: []string{"pull"}, Effect: Write, Args: "[REMOTE [BRANCH]]", Pos: []string{"remote", "branch"}, Max: -1},
		{Names: []string{"clone"}, Effect: Write, Args: "URL [NAME]", Pos: []string{"url", "name"}, Max: -1},
		{Names: []string{"push"}, Effect: Destructive, Args: "REMOTE BRANCH[:BRANCH]", Pos: []string{"remote", "branch"}, Max: -1},
	},
	Notes:        gitNotes,
	OutsideNotes: gitOutsideNotes,
	Note:         "Auth git only: fetch, pull, push, clone, ls-remote, remote show. Attach flag values with =. Local git: Bash in your worktree. No config or credential commands",
}

func init() {
	gitRenderer.Render = renderGit
	Register(Entry{
		Renderer:    gitRenderer,
		Label:       "git",
		Builtin:     true,
		NoReview:    true,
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

// ParseGit classifies one exec git argv (argv[0] is git): auth verbs only.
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
	}
	return gitRefuse("git %s runs locally: run it in Bash in your worktree; Kira follows it. exec git is for fetch, pull, push, clone, ls-remote and remote show", g.Verb)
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

// gitRemote classifies `remote show NAME`, the only remote query that reaches the server; the rest
// of `remote` is local and can hold URLs with credentials.
func gitRemote(g *GitCmd, rest []string) error {
	if len(rest) == 2 && rest[0] == "show" && reGitName.MatchString(rest[1]) {
		g.Sub, g.Remote = "show", rest[1]
		g.set(GitRead, Read)
		return nil
	}
	return gitRefuse("git remote supports show NAME only; other remote commands are local: run them in Bash")
}

func gitLsRemote(g *GitCmd, rest []string) error {
	a, err := g.parseFlags("ls-remote", rest)
	if err != nil {
		return err
	}
	if len(a.pos) < 1 || len(a.pos) > 2 {
		return gitRefuse("git ls-remote takes REMOTE [PATTERN]; attach flag values with =, as --sort=VALUE")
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
	if g.Verb == "push" {
		return gitPush(g, rest)
	}
	return gitFetchPull(g, g.Verb, rest)
}

func gitFetchPull(g *GitCmd, verb string, rest []string) error {
	a, err := g.parseFlags(verb, rest)
	if err != nil {
		return err
	}
	second := map[string]string{"fetch": "REFSPEC", "pull": "BRANCH"}[verb]
	if len(a.pos) > 2 {
		return gitRefuse("git %s takes [REMOTE [%s]]; attach flag values with =, as --depth=1", verb, second)
	}
	if len(a.pos) > 0 {
		if err := CheckGitName("remote", a.pos[0]); err != nil {
			return err
		}
		g.Remote = a.pos[0]
	}
	if len(a.pos) == 2 && verb == "fetch" {
		if !reGitPush.MatchString(a.pos[1]) {
			return gitRefuse("refspec %q is not accepted", a.pos[1])
		}
		g.PlusRef = strings.HasPrefix(a.pos[1], "+")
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
	a, err := g.parseFlags("push", rest)
	if err != nil {
		return err
	}
	if len(a.pos) != 2 {
		return gitRefuse("git push takes REMOTE BRANCH[:BRANCH], or --delete REMOTE NAME; attach flag values with =, as --push-option=VALUE")
	}
	if err := CheckGitName("remote", a.pos[0]); err != nil {
		return err
	}
	g.Remote = a.pos[0]
	ref := a.pos[1]
	if !reGitPush.MatchString(ref) {
		return gitRefuse("push refspec %q is not accepted (no empty source: delete with --delete REMOTE NAME)", ref)
	}
	g.Lease = a.has("force-with-lease")
	if a.has("delete") {
		if strings.Contains(ref, ":") {
			return gitRefuse("git push --delete takes a bare branch name")
		}
		g.Branch = branchShort(ref)
		g.set(GitPushDelete, Destructive)
		return nil
	}
	g.PlusRef = strings.HasPrefix(ref, "+")
	src, dst, _ := strings.Cut(strings.TrimPrefix(ref, "+"), ":")
	src, dst = branchShort(src), branchShort(dst)
	g.Branch = src
	g.From = cmpStr(dst, src)
	g.set(GitPush, Destructive)
	return nil
}
