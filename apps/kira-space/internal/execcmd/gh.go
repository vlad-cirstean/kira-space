package execcmd

import (
	"regexp"
	"slices"
	"strings"
	"time"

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

const ghDefaultHost = "github.com"

var ghRenderer = Renderer{
	Binary: "gh",
	Global: []string{"repo"},
	Flags: []Flag{
		{Long: "repo", Short: "R", Meta: "[HOST/]OWNER/REPO", Pattern: reGhRepo, Field: FieldNone},
		{Long: "state", Short: "s", Meta: "STATE", Enum: []string{"open", "closed", "merged", "all"}, Rank: RankTarget},
		{Long: "limit", Short: "L", Meta: "N", Pattern: reNum, Rank: RankOutput},
		{Long: "author", Short: "A", Meta: "USER", Pattern: reGhUser, Rank: RankTarget},
		{Long: "assignee", Short: "a", Meta: "USER", Pattern: reGhUser, Repeat: true, Rank: RankTarget},
		{Long: "base", Short: "B", Meta: "BRANCH", Pattern: reGhBranch, Rank: RankTarget},
		{Long: "head", Short: "H", Meta: "BRANCH", Pattern: reGhBranch, Rank: RankTarget},
		{Long: "label", Short: "l", Meta: "LABEL", Pattern: reGhLabel, Repeat: true, Field: "labels", Rank: RankTarget},
		{Long: "json", Meta: "FIELDS", Pattern: reGhJSON, Rank: RankOutput},
		{Long: "comments", Short: "c", Rank: RankOutput},
		{Long: "name-only", Rank: RankOutput},
		{Long: "log", Rank: RankOutput},
		{Long: "log-failed", Rank: RankOutput},
		{Long: "job", Short: "j", Meta: "ID", Pattern: reNum, Rank: RankTarget},
		{Long: "branch", Short: "b", Meta: "BRANCH", Pattern: reGhBranch, Rank: RankTarget},
		{Long: "workflow", Short: "w", Meta: "WF", Pattern: reGhWF, Rank: RankTarget},
		{Long: "status", Short: "s", Meta: "STATUS", Pattern: reGhStatus, Rank: RankTarget},
		{Long: "title", Short: "t", Meta: "TITLE", Rank: RankInput},
		{Long: "body", Short: "b", Meta: "TEXT", Shape: ShapeBody, Rank: RankInput},
		{Long: "body-file", Short: "F", Meta: "FILE", Shape: ShapePath, Field: "body", Rank: RankInput},
		{Long: "draft", Short: "d", Rank: RankMisc},
		{Long: "reviewer", Short: "r", Meta: "USER", Pattern: reGhUser, Repeat: true, Field: "reviewers", Rank: RankInput},
		{Long: "add-label", Meta: "LABEL", Pattern: reGhLabel, Repeat: true, Rank: RankInput},
		{Long: "remove-label", Meta: "LABEL", Pattern: reGhLabel, Repeat: true, Rank: RankInput},
		{Long: "add-reviewer", Meta: "USER", Pattern: reGhUser, Repeat: true, Rank: RankInput},
		{Long: "approve", Field: "review", Choice: true, Rank: RankInput},
		{Long: "comment", Field: "review", Choice: true, Rank: RankInput},
		{Long: "request-changes", Field: "review", Choice: true, Rank: RankInput},
		{Long: "merge", Field: "mergeMethod", Choice: true, Rank: RankInput},
		{Long: "squash", Field: "mergeMethod", Choice: true, Rank: RankInput},
		{Long: "rebase", Field: "mergeMethod", Choice: true, Rank: RankInput},
		{Long: "delete-branch", Short: "d", Rank: RankEffect},
		{Long: "auto", Field: "autoMerge", Rank: RankEffect},
		{Long: "yes", Field: "skipPrompt", Rank: RankEffect},
		{Long: "failed", Field: "failedOnly", Rank: RankTarget},
		{Long: "ref", Short: "r", Meta: "REF", Pattern: reGhBranch, Rank: RankTarget},
		{Long: "method", Short: "X", Meta: "METHOD", Enum: []string{"GET", "POST", "PUT", "PATCH", "DELETE"}, Rank: RankInput},
		{Long: "raw-field", Short: "f", Meta: "K=V", Pattern: reGhField, Repeat: true, Shape: ShapeKV, Field: "fields", Rank: RankInput},
		{Long: "field", Short: "F", Meta: "K=V", Pattern: reGhField, Repeat: true, Shape: ShapeKV, Field: "fields", Rank: RankInput},
		{Long: "hostname", Meta: "HOST", Pattern: reGhHost, Field: "host", Rank: RankTarget},
		{Long: "paginate", Rank: RankOutput},
	},
	Verbs: []Verb{
		{Names: []string{"pr"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"state", "limit", "base", "head", "author", "label", "json"}, Max: 0},
		{Names: []string{"issue"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"state", "limit", "author", "assignee", "label", "json"}, Max: 0},
		{Names: []string{"run"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"limit", "branch", "workflow", "status", "json"}, Max: 0},
		{Names: []string{"pr", "issue"}, Subs: []string{"view"}, Effect: Read, Args: "N", Pos: []string{"number"}, Flags: []string{"json", "comments"}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"view"}, Effect: Read, Args: "ID", Pos: []string{"run"}, Flags: []string{"json", "log", "log-failed", "job"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"diff"}, Effect: Read, Args: "N|BRANCH", Pos: []string{"pullRequest"}, Flags: []string{"name-only"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"checks"}, Effect: Read, Args: "N|BRANCH", Pos: []string{"pullRequest"}, Min: 1, Max: 1},
		{Names: []string{"workflow"}, Subs: []string{"list"}, Effect: Read, Max: 0},
		{Names: []string{"release"}, Subs: []string{"list"}, Effect: Read, Flags: []string{"limit"}, Max: 0},
		{Names: []string{"release"}, Subs: []string{"view"}, Effect: Read, Args: "TAG", Pos: []string{"tag"}, Flags: []string{"json"}, Min: 0, Max: 1},
		{Names: []string{"repo"}, Subs: []string{"view"}, Effect: Read, Flags: []string{"json"}, Max: 0},
		{Names: []string{"api"}, Effect: Read, Args: "ENDPOINT", Pos: []string{"endpoint"}, Flags: []string{"method", "raw-field", "field", "paginate", "hostname"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"create"}, Effect: Write, Flags: []string{"title", "body", "body-file", "base", "head", "draft", "label", "reviewer"},
			Need: [][]string{{"title"}, {"body", "body-file"}}, Max: 0},
		{Names: []string{"issue"}, Subs: []string{"create"}, Effect: Write, Flags: []string{"title", "body", "body-file", "label", "assignee"},
			Need: [][]string{{"title"}, {"body", "body-file"}}, Max: 0},
		{Names: []string{"pr", "issue"}, Subs: []string{"comment"}, Effect: Write, Args: "N", Pos: []string{"number"}, Flags: []string{"body", "body-file"}, Need: [][]string{{"body", "body-file"}}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"edit"}, Effect: Write, Args: "N", Pos: []string{"pullRequest"}, Flags: []string{"title", "body", "body-file", "add-label", "remove-label", "add-reviewer"}, Min: 1, Max: 1},
		{Names: []string{"issue"}, Subs: []string{"edit"}, Effect: Write, Args: "N", Pos: []string{"issue"}, Flags: []string{"title", "body", "body-file", "add-label", "remove-label"}, Min: 1, Max: 1},
		{Names: []string{"pr", "issue"}, Subs: []string{"close", "reopen"}, Effect: Write, Args: "N", Pos: []string{"number"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"ready"}, Effect: Write, Args: "N", Pos: []string{"pullRequest"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"review"}, Effect: Write, Args: "N", Pos: []string{"pullRequest"}, Flags: []string{"approve", "comment", "request-changes", "body"},
			Need: [][]string{{"approve", "comment", "request-changes"}}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"rerun"}, Effect: Write, Args: "ID", Pos: []string{"run"}, Flags: []string{"failed"}, Min: 1, Max: 1},
		{Names: []string{"run"}, Subs: []string{"cancel"}, Effect: Write, Args: "ID", Pos: []string{"run"}, Min: 1, Max: 1},
		{Names: []string{"workflow"}, Subs: []string{"run"}, Effect: Write, Args: "WF", Pos: []string{"workflow"}, Flags: []string{"ref", "raw-field"}, Min: 1, Max: 1},
		{Names: []string{"pr"}, Subs: []string{"merge"}, Effect: Destructive, Args: "N", Pos: []string{"pullRequest"}, Flags: []string{"merge", "squash", "rebase", "delete-branch", "auto"},
			Need: [][]string{{"merge", "squash", "rebase"}}, Min: 1, Max: 1},
		{Names: []string{"issue"}, Subs: []string{"delete"}, Effect: Destructive, Args: "N", Pos: []string{"issue"}, Flags: []string{"yes"}, Need: [][]string{{"yes"}}, Min: 1, Max: 1},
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
	res, err := renderGhCall(r, sp, argv, rc)
	return res, r.withForm(sp.Verb, err)
}

// renderGhCall renders the call after its verb matched, so every refusal can quote that verb.
func renderGhCall(r Renderer, sp verbSplit, argv []string, rc RenderCtx) (Result, error) {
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
	if err := renderGhVerb(r, sp.Word+" "+sp.Sub, p, args, rc); err != nil {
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

// ghEditFlags are the flags that change something on `pr edit` and `issue edit`.
var ghEditFlags = []string{"title", "body", "body-file", "add-label", "remove-label", "add-reviewer"}

func renderGhVerb(r Renderer, key string, p Parsed, args []string, rc RenderCtx) error {
	word, sub, _ := strings.Cut(key, " ")
	if len(args) == 1 && sub != "list" {
		if err := ghCheckArg(r, key, word, sub, args[0]); err != nil {
			return err
		}
	}
	if v, ok := p.Get("body-file"); ok {
		if _, err := worktreePath(r, "-F", v, rc); err != nil {
			return err
		}
	}
	if (key == "pr edit" || key == "issue edit") && !slices.ContainsFunc(ghEditFlags, p.Has) {
		return r.deny("%s needs something to change", key)
	}
	return nil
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
