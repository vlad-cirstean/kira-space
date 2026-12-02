package execcmd

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
)

var (
	reGhRepo    = regexp.MustCompile(`^([A-Za-z0-9.-]+/)?[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$`)
	reGhJSON    = regexp.MustCompile(`^[A-Za-z]+(,[A-Za-z]+)*$`)
	reGhUser    = regexp.MustCompile(`^(@me|[A-Za-z0-9][A-Za-z0-9-]*(\[bot\])?)$`)
	reGhBranch  = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._/-]*$`)
	reGhLabel   = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9 ._:/-]*$`)
	reGhHost    = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9.-]*$`)
	reGhWF      = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._ -]*$`)
	reGhField   = regexp.MustCompile(`^[A-Za-z0-9_.\[\]-]+=`)
	reGhName    = regexp.MustCompile(`^[A-Za-z0-9_.-]+$`)
	reGhStatus  = regexp.MustCompile(`^[a-z_]+$`)
	reGhTag     = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._/+-]*$`)
	reGhAPIPath = regexp.MustCompile(`^/?[A-Za-z0-9._~/-]+(\?[A-Za-z0-9._~=&%,-]*)?$`)
)

const (
	ghBodyShown   = 200
	ghDefaultHost = "github.com"
)

var ghRenderer = Renderer{
	Binary: "gh",
	Global: []string{"repo"},
	Flags: []Flag{
		{Long: "repo", Short: "R", Meta: "[HOST/]OWNER/REPO", Pattern: reGhRepo, Role: RoleTarget},
		{Long: "state", Short: "s", Meta: "STATE", Enum: []string{"open", "closed", "merged", "all"}, Role: RoleTarget},
		{Long: "limit", Short: "L", Meta: "N", Pattern: reNum, Role: RoleOutput},
		{Long: "author", Short: "A", Meta: "USER", Pattern: reGhUser, Role: RoleTarget},
		{Long: "assignee", Short: "a", Meta: "USER", Pattern: reGhUser, Repeat: true, Role: RoleTarget},
		{Long: "base", Short: "B", Meta: "BRANCH", Pattern: reGhBranch, Role: RoleTarget},
		{Long: "head", Short: "H", Meta: "BRANCH", Pattern: reGhBranch, Role: RoleTarget},
		{Long: "label", Short: "l", Meta: "LABEL", Pattern: reGhLabel, Repeat: true, Role: RoleTarget},
		{Long: "json", Meta: "FIELDS", Pattern: reGhJSON, Role: RoleOutput},
		{Long: "comments", Short: "c", Role: RoleOutput},
		{Long: "name-only", Role: RoleOutput},
		{Long: "log", Role: RoleOutput},
		{Long: "log-failed", Role: RoleOutput},
		{Long: "job", Short: "j", Meta: "ID", Pattern: reNum, Role: RoleTarget},
		{Long: "branch", Short: "b", Meta: "BRANCH", Pattern: reGhBranch, Role: RoleTarget},
		{Long: "workflow", Short: "w", Meta: "WF", Pattern: reGhWF, Role: RoleTarget},
		{Long: "status", Short: "s", Meta: "STATUS", Pattern: reGhStatus, Role: RoleTarget},
		{Long: "title", Short: "t", Meta: "TITLE"},
		{Long: "body", Short: "b", Meta: "TEXT", Shape: ShapeBody},
		{Long: "body-file", Short: "F", Meta: "FILE", Shape: ShapePath},
		{Long: "draft", Short: "d"},
		{Long: "reviewer", Short: "r", Meta: "USER", Pattern: reGhUser, Repeat: true},
		{Long: "add-label", Meta: "LABEL", Pattern: reGhLabel, Repeat: true},
		{Long: "remove-label", Meta: "LABEL", Pattern: reGhLabel, Repeat: true},
		{Long: "add-reviewer", Meta: "USER", Pattern: reGhUser, Repeat: true},
		{Long: "approve"},
		{Long: "comment"},
		{Long: "request-changes"},
		{Long: "merge"},
		{Long: "squash"},
		{Long: "rebase"},
		{Long: "delete-branch", Short: "d"},
		{Long: "auto"},
		{Long: "yes"},
		{Long: "failed"},
		{Long: "ref", Short: "r", Meta: "REF", Pattern: reGhBranch, Role: RoleTarget},
		{Long: "raw-field", Short: "f", Meta: "K=V", Pattern: reGhField, Repeat: true, Shape: ShapeKV},
		{Long: "field", Short: "F", Meta: "K=V", Pattern: reGhField, Repeat: true, Shape: ShapeKV},
		{Long: "method", Short: "X", Meta: "METHOD", Enum: []string{"GET", "POST", "PUT", "PATCH", "DELETE"}},
		{Long: "hostname", Meta: "HOST", Pattern: reGhHost, Role: RoleTarget},
		{Long: "paginate", Role: RoleOutput},
	},
	Verbs: []Verb{
		{Names: []string{"pr"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"state", "limit", "base", "head", "author", "label", "json"}, Max: 0},
		{Names: []string{"issue"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"state", "limit", "author", "assignee", "label", "json"}, Max: 0},
		{Names: []string{"run"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"limit", "branch", "workflow", "status", "json"}, Max: 0},
		{Names: []string{"pr", "issue"}, Subs: []string{"view"}, Effect: Read, Args: "N", Flags: []string{"json", "comments"}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"view"}, Effect: Read, Args: "ID", Flags: []string{"json", "log", "log-failed", "job"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"diff"}, Effect: Read, Args: "N|BRANCH", Flags: []string{"name-only"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"checks"}, Effect: Read, Args: "N|BRANCH", Min: 1, Max: 1},
		{Names: []string{"workflow"}, Subs: []string{"list"}, Effect: Read, Max: 0},
		{Names: []string{"release"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"limit"}, Max: 0},
		{Names: []string{"release"}, Subs: []string{"view"}, Effect: Read, Args: "TAG", Flags: []string{"json"}, Min: 0, Max: 1},
		{Names: []string{"repo"}, Subs: []string{"view"}, Effect: Read, Flags: []string{"json"}, Max: 0},
		{Names: []string{"api"}, Effect: Read, Args: "ENDPOINT", Flags: []string{"method", "raw-field", "field", "paginate", "hostname"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"create"}, Effect: Write, Flags: []string{"title", "body", "body-file", "base", "head", "draft", "label", "reviewer"},
			Need: [][]string{{"title"}, {"body", "body-file"}}, Max: 0},
		{Names: []string{"issue"}, Subs: []string{"create"}, Effect: Write, Flags: []string{"title", "body", "body-file", "label", "assignee"},
			Need: [][]string{{"title"}, {"body", "body-file"}}, Max: 0},
		{Names: []string{"pr", "issue"}, Subs: []string{"comment"}, Effect: Write, Args: "N", Flags: []string{"body", "body-file"}, Need: [][]string{{"body", "body-file"}}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"edit"}, Effect: Write, Args: "N", Flags: []string{"title", "body", "body-file", "add-label", "remove-label", "add-reviewer"}, Min: 1, Max: 1},
		{Names: []string{"issue"}, Subs: []string{"edit"}, Effect: Write, Args: "N", Flags: []string{"title", "body", "body-file", "add-label", "remove-label"}, Min: 1, Max: 1},
		{Names: []string{"pr", "issue"}, Subs: []string{"close", "reopen"}, Effect: Write, Args: "N", Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"ready"}, Effect: Write, Args: "N", Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"review"}, Effect: Write, Args: "N", Flags: []string{"approve", "comment", "request-changes", "body"},
			Need: [][]string{{"approve", "comment", "request-changes"}}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"rerun"}, Effect: Write, Args: "ID", Flags: []string{"failed"}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"cancel"}, Effect: Write, Args: "ID", Min: 1, Max: 1},
		{Names: []string{"workflow"}, Subs: []string{"run"}, Effect: Write, Args: "WF", Flags: []string{"ref", "raw-field"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"merge"}, Effect: Destructive, Args: "N", Flags: []string{"merge", "squash", "rebase", "delete-branch", "auto"},
			Need: [][]string{{"merge", "squash", "rebase"}}, Min: 1, Max: 1},
		{Names: []string{"issue"}, Subs: []string{"delete"}, Effect: Destructive, Args: "N", Flags: []string{"yes"}, Need: [][]string{{"yes"}}, Min: 1, Max: 1},
	},
	Notes:        ghNotes,
	OutsideNotes: ghOutsideNotes,
	Split:        true,
	Note:         "api: no graphql or placeholders; -f and -F need -X",
}

func init() {
	ghRenderer.Render = renderGh
	Register(Entry{
		Renderer: ghRenderer,
		Label:    "gh",
		Setup: clisetup.Setup{
			DocsURL: "https://cli.github.com/",
			Steps: []clisetup.Step{
				{Purpose: clisetup.PurposeInstall, OS: "darwin", Command: "brew install gh"},
				{Purpose: clisetup.PurposeInstall, OS: "linux", Command: "sudo apt install gh"},
				{Purpose: clisetup.PurposeInstall, OS: "windows", Command: "winget install --id GitHub.cli"},
				{Purpose: clisetup.PurposeLogin, Command: "gh auth login"},
				{Purpose: clisetup.PurposeCheck, Command: "gh auth status"},
			},
		},
		VersionArgs: []string{"--version"},
		Target:      TargetName,
		TargetLabel: "repository",
		Defaults:    Levels{Read: Allow, Write: Ask, Destructive: Ask},
		PassEnv:     []string{"GH_CONFIG_DIR", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"},
		SetEnv:      []string{"GH_PROMPT_DISABLED=1", "GH_NO_UPDATE_NOTIFIER=1", "GH_SPINNER_DISABLED=1", "GH_PAGER=", "NO_COLOR=1", "CLICOLOR=0"},
		Timeout:     2 * time.Minute,
	})
}

func renderGh(argv []string, rc RenderCtx) (Result, error) {
	r := ghRenderer
	if err := noTemplates(r, argv); err != nil {
		return Result{}, err
	}
	sp, err := r.split(argv[1:], func(word, _ string) error {
		if word == "auth" || word == "config" {
			return credential("gh", "gh "+word)
		}
		return nil
	})
	if err != nil {
		return Result{}, err
	}
	p, err := r.forVerb(sp.Verb).parseFlags(sp.Rest)
	if err != nil {
		return Result{}, err
	}
	p, args, err := r.finish(sp, p)
	if err != nil {
		return Result{}, err
	}
	res := Result{Binary: "gh", Verb: sp.Word, Effect: sp.Verb.Effect, Argv: argv}
	if sp.Word == "api" {
		if err := renderGhAPI(r, p, args[0], &res); err != nil {
			return Result{}, err
		}
		return res, nil
	}
	repo, ok := p.Get("repo")
	if !ok {
		return Result{}, r.deny("-R is required")
	}
	res.Repo = ghTarget(repo, "")
	res.Details = append(res.Details, Detail{"Repository", strings.TrimPrefix(res.Repo, hostOf(res.Repo)+"/")}, Detail{"Host", hostOf(res.Repo)})
	if err := renderGhVerb(r, sp.Word+" "+sp.Sub, p, args, rc, &res); err != nil {
		return Result{}, err
	}
	return res, nil
}

// ghTarget is HOST/OWNER/REPO for a -R value; host defaults to github.com.
func ghTarget(repo, host string) string {
	if strings.Count(repo, "/") == 2 {
		return repo
	}
	if host == "" {
		host = ghDefaultHost
	}
	return host + "/" + repo
}

func hostOf(target string) string {
	h, _, _ := strings.Cut(target, "/")
	return h
}

func ghNoun(word string) string {
	if word == "pr" {
		return "pull request"
	}
	return word
}

// ghShown cuts text for the card to its first ghBodyShown runes.
func ghShown(s string) string {
	if utf8.RuneCountInString(s) <= ghBodyShown {
		return s
	}
	return string([]rune(s)[:ghBodyShown]) + "..."
}

// ghFixed maps verbs whose summary is a template over the noun, the subcommand and the first arg.
var ghFixed = map[string]string{
	"pr list": "List {noun}s", "issue list": "List {noun}s",
	"pr view": "View {noun} {n}", "issue view": "View {noun} {n}", "run view": "View {noun} {n}",
	"pr diff":       "Show diff of pull request {n}",
	"pr checks":     "Show checks of pull request {n}",
	"run list":      "List workflow runs",
	"workflow list": "List workflows",
	"release list":  "List releases",
	"release view":  "View release {n}",
	"repo view":     "View repository",
	"pr comment":    "Comment on {noun} {n}", "issue comment": "Comment on {noun} {n}",
	"pr ready": "Mark pull request {n} ready for review",
	"pr close": "{Sub} {noun} {n}", "pr reopen": "{Sub} {noun} {n}", "issue close": "{Sub} {noun} {n}", "issue reopen": "{Sub} {noun} {n}",
	"run cancel":   "Cancel workflow run {n}",
	"issue delete": "Delete issue {n}",
}

// ghCtx is what one gh verb render shares between its helpers.
type ghCtx struct {
	r    Renderer
	key  string
	sub  string
	noun string
	n    string // first arg
	p    Parsed
	res  *Result
}

func (c ghCtx) add(label, value string) { c.res.Details = append(c.res.Details, Detail{label, value}) }

func renderGhVerb(r Renderer, key string, p Parsed, args []string, rc RenderCtx, res *Result) error {
	word, sub, _ := strings.Cut(key, " ")
	c := ghCtx{r: r, key: key, sub: sub, noun: ghNoun(word), p: p, res: res}
	if len(args) > 0 {
		c.n = args[0]
	}
	if len(args) == 1 && sub != "list" {
		if err := ghCheckArg(r, key, word, sub, c.n); err != nil {
			return err
		}
	}
	if err := c.addCommonDetails(rc); err != nil {
		return err
	}
	return c.summarise()
}

// ghCheckArg validates the single positional arg of a verb.
func ghCheckArg(r Renderer, key, word, sub, n string) error {
	switch {
	case word == "pr" && (sub == "view" || sub == "diff" || sub == "checks"):
		if !reNum.MatchString(n) && !reGhBranch.MatchString(n) {
			return r.deny("pull request %q is not accepted", n)
		}
	case word == "release":
		if !reGhTag.MatchString(n) {
			return r.deny("tag %q is not accepted", n)
		}
	case word == "workflow":
		if !reGhWF.MatchString(n) {
			return r.deny("workflow %q is not accepted", n)
		}
	case !reNum.MatchString(n):
		return r.deny("%s needs a number, got %q", key, n)
	}
	return nil
}

// addCommonDetails adds the body, title and label details every writing verb can carry.
func (c ghCtx) addCommonDetails(rc RenderCtx) error {
	if v, ok := c.p.Get("body-file"); ok {
		if _, err := worktreePath(c.r, "-F", v, rc); err != nil {
			return err
		}
		c.add("Body file", v)
	}
	if v, ok := c.p.Get("title"); ok {
		c.add("Title", ghShown(v))
	}
	if v, ok := c.p.Get("body"); ok {
		c.add("Body", ghShown(v))
	}
	for _, l := range []string{"add-label", "remove-label", "add-reviewer"} {
		if v := c.p.All(l); len(v) > 0 {
			c.add(capitalize(strings.ReplaceAll(l, "-", " ")), strings.Join(v, ", "))
		}
	}
	return nil
}

func (c ghCtx) summarise() error {
	if tmpl, ok := ghFixed[c.key]; ok {
		c.res.Summary = strings.NewReplacer("{noun}", c.noun, "{n}", c.n, "{Sub}", capitalize(c.sub)).Replace(tmpl)
		return nil
	}
	switch c.key {
	case "pr create", "issue create":
		return c.create()
	case "pr edit", "issue edit":
		if !c.p.Has("title") && !c.p.Has("body") && !c.p.Has("body-file") && !c.p.Has("add-label") && !c.p.Has("remove-label") && !c.p.Has("add-reviewer") {
			return c.r.deny("%s needs something to change", c.key)
		}
		c.res.Summary = "Edit " + c.noun + " " + c.n
	case "pr review":
		return c.review()
	case "run rerun":
		c.res.Summary = "Rerun workflow run " + c.n
		if c.p.Has("failed") {
			c.res.Summary = "Rerun failed jobs of workflow run " + c.n
		}
	case "workflow run":
		c.res.Summary = "Run workflow " + c.n
		if ref, ok := c.p.Get("ref"); ok {
			c.add("Ref", ref)
		}
		if f := c.p.All("raw-field"); len(f) > 0 {
			c.add("Inputs", strings.Join(envNames(f), ", "))
		}
	case "pr merge":
		return c.merge()
	default:
		return c.r.deny("subcommand %q is not supported", c.key)
	}
	return nil
}

func (c ghCtx) create() error {
	t, _ := c.p.Get("title")
	c.res.Summary = "Create " + c.noun + ": " + ghShown(t)
	return nil
}

func (c ghCtx) review() error {
	for _, k := range []string{"approve", "comment", "request-changes"} {
		if c.p.Has(k) {
			c.add("Review", k)
		}
	}
	c.res.Summary = "Review pull request " + c.n
	return nil
}

func (c ghCtx) merge() error {
	how := ""
	for _, k := range []string{"merge", "squash", "rebase"} {
		if c.p.Has(k) {
			how = k
		}
	}
	c.res.Summary = fmt.Sprintf("Merge pull request %s (%s)", c.n, how)
	c.add("Method", how)
	if c.p.Has("delete-branch") {
		c.add("Branch", "deleted after merge")
	}
	if c.p.Has("auto") {
		c.add("Auto", "merges when checks pass")
	}
	return nil
}

// ghRepoSecrets are repository sub-resources an api write may never touch: they hold or grant access.
var ghRepoSecrets = map[string]bool{
	"secrets": true, "variables": true, "collaborators": true, "hooks": true, "keys": true, "protection": true,
	"rulesets": true, "transfer": true, "invitations": true, "environments": true, "dependabot": true, "codespaces": true,
}

// renderGhAPI classifies one `gh api` call: method from -X, target from the endpoint.
func renderGhAPI(r Renderer, p Parsed, endpoint string, res *Result) error {
	if p.Has("repo") {
		return r.deny("api takes no -R; name the repository in the endpoint")
	}
	if strings.ContainsAny(endpoint, "{}") {
		return r.deny("api endpoint placeholders are not accepted; name the repository")
	}
	path, _, _ := strings.Cut(strings.TrimPrefix(endpoint, "/"), "?")
	segs := strings.Split(path, "/")
	if !reGhAPIPath.MatchString(endpoint) || strings.Contains(path, "..") || strings.Contains(path, "//") || strings.HasSuffix(path, "/") {
		return r.deny("api endpoint %q is not accepted", endpoint)
	}
	if strings.EqualFold(segs[0], "graphql") {
		return r.deny("api graphql is not accepted")
	}
	fields, err := ghAPIFields(r, p)
	if err != nil {
		return err
	}
	method, ok := p.Get("method")
	switch {
	case !ok && len(fields) > 0:
		flag := "-F"
		if p.Has("raw-field") {
			flag = "-f"
		}
		return r.deny("%q needs -X METHOD", flag)
	case !ok:
		method = "GET"
	}
	if p.Has("paginate") && method != "GET" {
		return r.deny("--paginate needs GET")
	}
	host, _ := p.Get("hostname")
	if host == "" {
		host = ghDefaultHost
	}
	res.Repo = host
	inRepo := len(segs) >= 3 && segs[0] == "repos" && reGhName.MatchString(segs[1]) && reGhName.MatchString(segs[2])
	if inRepo {
		res.Repo = host + "/" + segs[1] + "/" + segs[2]
	}
	if method != "GET" {
		if err := ghAPIWriteGuard(r, method, inRepo, segs); err != nil {
			return err
		}
	}
	res.Effect = MethodEffect(method)
	res.Summary = "API " + method + " " + path
	res.Details = append(res.Details, Detail{"Method", method}, Detail{"Endpoint", endpoint}, Detail{"Host", host})
	if inRepo {
		res.Details = append(res.Details, Detail{"Repository", segs[1] + "/" + segs[2]})
	}
	if len(fields) > 0 {
		res.Details = append(res.Details, Detail{"Fields", strings.Join(envNames(fields), ", ")})
	}
	return nil
}

// ghAPIFields returns the -f and -F field values after refusing file reads and placeholders.
func ghAPIFields(r Renderer, p Parsed) ([]string, error) {
	for _, v := range p.All("field") {
		if _, val, _ := strings.Cut(v, "="); strings.HasPrefix(val, "@") {
			return nil, r.deny("api -F values starting with @ read a file; not accepted")
		}
	}
	fields := slices.Concat(p.All("raw-field"), p.All("field"))
	for _, v := range fields {
		if strings.ContainsAny(v, "{}") {
			return nil, r.deny("api field values with placeholders are not accepted")
		}
	}
	return fields, nil
}

// ghAPIWriteGuard limits a non-GET api call to repository sub-resources that grant no access.
func ghAPIWriteGuard(r Renderer, method string, inRepo bool, segs []string) error {
	if !inRepo {
		return r.deny("api %s is accepted only under repos/OWNER/REPO/", method)
	}
	if len(segs) == 3 {
		return r.deny("api %s on the repository itself is not accepted", method)
	}
	for _, s := range segs[3:] {
		if ghRepoSecrets[strings.ToLower(s)] {
			return r.deny("api %s on %s is not accepted", method, s)
		}
	}
	return nil
}
