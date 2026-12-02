package execcmd

import (
	"fmt"
	"regexp"
	"strings"

	"sigs.k8s.io/yaml"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

var (
	reCtx     = regexp.MustCompile(`^[A-Za-z0-9@._:/-]+$`)
	reNS      = regexp.MustCompile(`^[a-z0-9]([-a-z0-9.]*[a-z0-9])?$`)
	reSel     = regexp.MustCompile(`^[A-Za-z0-9_./=!,() -]+$`)
	reNum     = regexp.MustCompile(`^[0-9]+$`)
	reTail    = regexp.MustCompile(`^[1-9][0-9]{0,4}$`)
	reLogTail = regexp.MustCompile(`^([1-9][0-9]{0,3}|10000)$`)
	reSince   = regexp.MustCompile(`^[0-9]+[smh]$`)
	reName    = regexp.MustCompile(`^[A-Za-z0-9]([-A-Za-z0-9._:]*[A-Za-z0-9])?$`)
	reKind    = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9.,-]*$`)
	reRef     = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9.-]*/[A-Za-z0-9]([-A-Za-z0-9._:]*[A-Za-z0-9])?$`)
)

const applyManifestMax = 64 << 10

var kubectlRenderer = Renderer{
	Binary: "kubectl",
	Global: []string{"context", "namespace"},
	Flags: []Flag{
		{Long: "context", Meta: "CTX", Pattern: reCtx, Role: RoleTarget},
		{Long: "namespace", Short: "n", Meta: "NS", Pattern: reNS, Role: RoleTarget},
		{Long: "selector", Short: "l", Meta: "SEL", Pattern: reSel, Role: RoleTarget},
		{Long: "output", Short: "o", Meta: "FMT", Enum: []string{"wide", "yaml", "json", "name"}, Role: RoleOutput},
		{Long: "show-labels", Role: RoleOutput},
		{Long: "all-namespaces", Short: "A", Role: RoleTarget},
		{Long: "container", Short: "c", Meta: "NAME", Pattern: reName, Role: RoleTarget},
		{Long: "containers", Role: RoleOutput},
		{Long: "tail", Meta: "N", Pattern: reTail, Role: RoleOutput},
		{Long: "since", Meta: "DUR", Pattern: reSince, Role: RoleOutput},
		{Long: "previous", Short: "p", Role: RoleOutput},
		{Long: "replicas", Meta: "N", Pattern: reNum},
		{Long: "to-revision", Meta: "N", Pattern: reNum},
		{Long: "dry-run", Meta: "MODE", Enum: []string{"client", "server"}},
		{Long: "filename", Short: "f", Meta: "FILE", Shape: ShapePath},
		{Long: "kustomize", Short: "k", Meta: "DIR", Shape: ShapePath},
	},
	Verbs: []Verb{
		{Names: []string{"get"}, Effect: Read, Args: "KIND [NAME...]", Flags: []string{"selector", "output", "all-namespaces", "show-labels"}, Min: 1, Max: -1},
		{Names: []string{"describe"}, Effect: Read, Args: "KIND [NAME...]", Flags: []string{"selector", "all-namespaces"}, Min: 1, Max: -1},
		{Names: []string{"logs"}, Effect: Read, Args: "POD", Flags: []string{"container", "tail", "since", "previous"}, Min: 1, Max: 1},
		{Names: []string{"api-resources"}, Effect: Read, Flags: []string{"output"}, Min: 0, Max: 0},
		{Names: []string{"config"}, Subs: []string{"get-contexts", "current-context"}, Effect: Read, Min: 0, Max: 0},
		{Names: []string{"top"}, Effect: Read, Args: "pod|node [NAME]", Flags: []string{"selector", "all-namespaces", "containers"}, Min: 1, Max: 2},
		{Names: []string{"rollout"}, Subs: []string{"status", "history"}, Effect: Read, Args: "KIND/NAME", Min: 1, Max: 2},
		{Names: []string{"apply"}, Effect: Write, Flags: []string{"filename", "kustomize", "dry-run"}, Need: [][]string{{"filename", "kustomize"}}, Min: 0, Max: 0},
		{Names: []string{"scale"}, Effect: Write, Args: "KIND/NAME", Flags: []string{"replicas", "dry-run"}, Need: [][]string{{"replicas"}}, Min: 1, Max: 2},
		{Names: []string{"rollout"}, Subs: []string{"restart", "pause", "resume"}, Effect: Write, Args: "KIND/NAME", Min: 1, Max: 2},
		{Names: []string{"rollout"}, Subs: []string{"undo"}, Effect: Write, Args: "KIND/NAME", Flags: []string{"to-revision"}, Min: 1, Max: 2},
		{Names: []string{"delete"}, Effect: Destructive, Args: "KIND NAME... | -f FILE", Flags: []string{"filename", "dry-run"}, Min: 0, Max: -1},
		{Names: []string{"exec"}, Effect: Write, Args: "POD -- CMD...", Flags: []string{"container"}, Min: 1, Max: 1},
	},
	Notes:        kubectlNotes,
	OutsideNotes: kubectlOutsideNotes,
	Note:         "Files in the worktree. exec has no -i/-t and always asks. config needs no --context. get secret -o yaml|json returns JSON with values redacted; describe secret is refused",
}

func init() {
	kubectlRenderer.Render = renderKubectl
	Register(Entry{
		Renderer: kubectlRenderer,
		Label:    "kubectl",
		Setup: clisetup.Setup{
			DocsURL: "https://kubernetes.io/docs/tasks/tools/",
			Steps: []clisetup.Step{
				{Purpose: clisetup.PurposeInstall, OS: "darwin", Command: "brew install kubectl"},
				{Purpose: clisetup.PurposeInstall, OS: "linux", Command: "sudo snap install kubectl --classic"},
				{Purpose: clisetup.PurposeInstall, OS: "windows", Command: "winget install -e --id Kubernetes.kubectl"},
				{Purpose: clisetup.PurposeCheck, Command: "kubectl version --client"},
			},
		},
		VersionArgs: []string{"version", "--client"},
		Target:      TargetName,
		TargetLabel: "context",
		Defaults:    Levels{Read: Ask, Write: Ask, Destructive: Ask},
	})
}

// splitRemote cuts the remote command after `--` (kubectl exec) off the args.
func splitRemote(args []string) (local, remote []string) {
	for i, a := range args {
		if a == "--" {
			return args[:i], args[i+1:]
		}
	}
	return args, nil
}

// kubectlGuards checks --context and the `--` remote command against the verb.
func kubectlGuards(r Renderer, p Parsed, v Verb, remote []string) (ctxName string, err error) {
	isConfig := v.Names[0] == "config"
	ctxName, ok := p.Get("context")
	switch {
	case !ok && !isConfig:
		return "", r.deny("--context is required")
	case ok && isConfig:
		return "", r.deny("config takes no --context; get-contexts lists them")
	case v.Names[0] == "exec" && len(remote) == 0:
		return "", r.deny("exec needs a command after --")
	case v.Names[0] != "exec" && remote != nil:
		return "", r.deny("-- is only allowed for exec")
	}
	return ctxName, nil
}

// kubectlKey is the verb as written: `rollout undo`, `get`.
func kubectlKey(pos []string, v Verb) string {
	if len(v.Subs) > 0 && len(pos) > 1 {
		return pos[0] + " " + pos[1]
	}
	return pos[0]
}

func renderKubectl(argv []string, rc RenderCtx) (Result, error) {
	r := kubectlRenderer
	args, remote := splitRemote(argv[1:])
	p, err := r.parseFlags(args)
	if err != nil {
		return Result{}, err
	}
	v, rest, err := r.match(p.Pos)
	if err != nil {
		return Result{}, err
	}
	if err := r.checkFlags(p, v, kubectlKey(p.Pos, v)); err != nil {
		return Result{}, err
	}
	ctxName, err := kubectlGuards(r, p, v, remote)
	if err != nil {
		return Result{}, err
	}
	ns, _ := p.Get("namespace")
	res := Result{Binary: "kubectl", Verb: p.Pos[0], Effect: v.Effect, Argv: argv, Context: ctxName}
	if ctxName != "" {
		res.Details = append(res.Details, Detail{"Context", ctxName})
	}
	if ns != "" {
		res.Details = append(res.Details, Detail{"Namespace", ns})
	}
	if sel, ok := p.Get("selector"); ok {
		res.Details = append(res.Details, Detail{"Selector", sel})
	}
	where := ""
	if ns != "" {
		where = " in " + ns
	} else if p.Has("all-namespaces") {
		where = " in all namespaces"
	}
	if err := renderKubectlVerb(r, p, rc, v.Names[0], rest, remote, where, &res); err != nil {
		return Result{}, err
	}
	if o, ok := p.Get("output"); ok {
		res.Details = append(res.Details, Detail{"Output", o})
	}
	if m, ok := p.Get("dry-run"); ok {
		// A dry run changes nothing.
		res.Effect = Read
		res.Prompt = false
		res.Summary += " (dry run " + m + ")"
	}
	return res, nil
}

// renderKubectlVerb fills the summary and details of one verb.
func renderKubectlVerb(r Renderer, p Parsed, rc RenderCtx, verb string, rest, remote []string, where string, res *Result) error {
	switch verb {
	case "config":
		res.Summary = "Show the current kube context"
		if p.Pos[1] == "get-contexts" {
			res.Summary = "List kube contexts"
		}
	case "api-resources":
		res.Summary = "List API resource kinds"
	case "get", "describe":
		return renderKubeGet(r, p, rest, where, res)
	case "logs":
		return renderKubeLogs(r, p, rest, where, res)
	case "top":
		return renderKubeTop(r, rest, where, res)
	case "rollout":
		if err := checkTarget(r, rest); err != nil {
			return err
		}
		res.Summary = fmt.Sprintf("%s rollout of %s%s", capitalize(p.Pos[1]), strings.ReplaceAll(strings.Join(rest, " "), "/", " "), where)
	case "scale":
		return renderKubeScale(r, p, rest, where, res)
	case "delete":
		return renderDelete(r, p, rc, rest, where, res)
	case "apply":
		return renderApply(r, p, rc, where, res)
	case "exec":
		if err := checkRef(r, rest[0]); err != nil {
			return err
		}
		res.Summary = fmt.Sprintf("Run command in pod %s%s", rest[0], where)
		res.Prompt = true
		res.Details = append(res.Details, Detail{"Runs", strings.Join(remote, " ")})
		if c, ok := p.Get("container"); ok {
			res.Details = append(res.Details, Detail{"Container", c})
		}
	}
	return nil
}

func renderKubeGet(r Renderer, p Parsed, rest []string, where string, res *Result) error {
	if err := checkKind(r, rest[0]); err != nil {
		return err
	}
	if err := checkNames(r, rest[1:]); err != nil {
		return err
	}
	if secretKinds(rest[0]) {
		if p.Pos[0] == "describe" {
			return r.deny("describe secret is not supported; get secret -o yaml|json returns the keys with values redacted")
		}
		res.Secrets = true
	}
	res.Summary = fmt.Sprintf("%s %s%s", capitalize(p.Pos[0]), strings.Join(rest, " "), where)
	return nil
}

func renderKubeLogs(r Renderer, p Parsed, rest []string, where string, res *Result) error {
	if err := checkRef(r, rest[0]); err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Read logs of %s%s", rest[0], where)
	for _, l := range []string{"container", "tail", "since"} {
		if x, ok := p.Get(l); ok {
			res.Details = append(res.Details, Detail{capitalize(l), x})
		}
	}
	return nil
}

func renderKubeTop(r Renderer, rest []string, where string, res *Result) error {
	if !contains([]string{"pod", "pods", "node", "nodes"}, rest[0]) {
		return r.deny("top supports pod or node")
	}
	if err := checkNames(r, rest[1:]); err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Show %s usage%s", rest[0], where)
	return nil
}

func renderKubeScale(r Renderer, p Parsed, rest []string, where string, res *Result) error {
	n, _ := p.Get("replicas")
	if err := checkTarget(r, rest); err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Scale %s to %s%s", strings.ReplaceAll(strings.Join(rest, " "), "/", " "), n, where)
	res.Details = append(res.Details, Detail{"Replicas", n})
	return nil
}

func renderDelete(r Renderer, p Parsed, rc RenderCtx, rest []string, where string, res *Result) error {
	if f, ok := p.Get("filename"); ok {
		if len(rest) > 0 {
			return r.deny("delete -f takes no names")
		}
		abs, err := fileArg(r, f, rc)
		if err != nil {
			return err
		}
		res.Summary = fmt.Sprintf("Delete resources in %s%s", f, where)
		res.Details = append(res.Details, Detail{"File", f})
		if kinds := manifestKinds(abs); len(kinds) > 0 {
			res.Facts = append(res.Facts, Note{Text: "Deletes: " + strings.Join(kinds, ", ") + "."})
		}
		return nil
	}
	if len(rest) < 2 {
		return r.deny("delete needs KIND NAME... or -f FILE")
	}
	if err := checkKind(r, rest[0]); err != nil {
		return err
	}
	if err := checkNames(r, rest[1:]); err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Delete %s %s%s", rest[0], strings.Join(rest[1:], " "), where)
	return nil
}

func renderApply(r Renderer, p Parsed, rc RenderCtx, where string, res *Result) error {
	f, hasF := p.Get("filename")
	path, label := f, "File"
	if !hasF {
		path, _ = p.Get("kustomize")
		label = "Directory"
	}
	abs, err := fileArg(r, path, rc)
	if err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Apply %s%s", path, where)
	res.Details = append(res.Details, Detail{label, path})
	if hasF {
		if kinds := manifestKinds(abs); len(kinds) > 0 {
			res.Details = append(res.Details, Detail{"Resources", strings.Join(kinds, ", ")})
			res.Facts = append(res.Facts, Note{Text: "Creates or updates: " + strings.Join(kinds, ", ") + "."})
		}
	}
	return nil
}

// fileArg checks a -f/-k path is a plain path inside the worktree and returns it resolved.
func fileArg(r Renderer, path string, rc RenderCtx) (string, error) {
	if path == "-" || strings.Contains(path, "://") {
		return "", r.deny("-f/-k must name a file or directory in the worktree, not stdin or a URL")
	}
	if rc.Worktree == "" {
		return "", r.deny("-f/-k paths need a session worktree")
	}
	abs, err := InsideWorktree(rc.Worktree, path)
	if err != nil {
		return "", r.deny("%q: %v", path, err)
	}
	return abs, nil
}

// manifestKinds lists the distinct kinds of the documents in a small manifest file, in order; nil on any problem.
func manifestKinds(abs string) []string {
	st, err := fileservice.Host().Stat(abs)
	if err != nil || !st.Mode.IsRegular() || st.Size > applyManifestMax {
		return nil
	}
	b, err := fileservice.Host().ReadFile(abs)
	if err != nil {
		return nil
	}
	var out []string
	for _, doc := range strings.Split(string(b), "\n---") {
		var m struct {
			Kind string `json:"kind"`
		}
		if yaml.Unmarshal([]byte(doc), &m) != nil || m.Kind == "" || contains(out, m.Kind) {
			continue
		}
		out = append(out, m.Kind)
	}
	return out
}

func checkKind(r Renderer, s string) error {
	if !reKind.MatchString(s) && !reRef.MatchString(s) {
		return r.deny("resource kind %q is not accepted", s)
	}
	return nil
}

func checkRef(r Renderer, s string) error {
	if !reName.MatchString(s) && !reRef.MatchString(s) {
		return r.deny("name %q is not accepted", s)
	}
	return nil
}

func checkNames(r Renderer, names []string) error {
	for _, n := range names {
		if !reName.MatchString(n) {
			return r.deny("name %q is not accepted", n)
		}
	}
	return nil
}

// checkTarget accepts KIND/NAME or KIND NAME.
func checkTarget(r Renderer, rest []string) error {
	if len(rest) == 1 {
		if !reRef.MatchString(rest[0]) {
			return r.deny("expected KIND/NAME, got %q", rest[0])
		}
		return nil
	}
	if err := checkKind(r, rest[0]); err != nil {
		return err
	}
	return checkNames(r, rest[1:])
}

func capitalize(s string) string {
	if s == "" {
		return s
	}
	return strings.ToUpper(s[:1]) + s[1:]
}

func contains(l []string, s string) bool {
	for _, x := range l {
		if x == s {
			return true
		}
	}
	return false
}

// WithJSONOutput appends -o json to a kubectl get that names no output format, so a select filter gets parsed JSON.
// Other verbs and an agent-chosen format stay as sent.
func WithJSONOutput(argv []string) ([]string, bool) {
	if len(argv) < 2 || argv[0] != "kubectl" || argv[1] != "get" {
		return argv, false
	}
	if f, ok := kubectlOutput(argv); !ok || f != "" {
		return argv, false
	}
	return withOutputJSON(argv), true
}

// kubectlOutput is the -o format the renderer's own flag parser reads from argv, so every spelling
// (-o yaml, --output yaml, --output=yaml) counts. ok is false when the argv does not parse.
func kubectlOutput(argv []string) (format string, ok bool) {
	args, _ := splitRemote(argv[1:])
	p, err := kubectlRenderer.parseFlags(args)
	if err != nil {
		return "", false
	}
	format, _ = p.Get("output")
	return format, true
}

// withOutputJSON adds a final -o json (last value wins in kubectl), placed before any `--`.
func withOutputJSON(argv []string) []string {
	at := len(argv)
	for i, a := range argv {
		if a == "--" {
			at = i
			break
		}
	}
	out := append([]string(nil), argv[:at]...)
	out = append(out, "-o", "json")
	return append(out, argv[at:]...)
}

// secretKinds reports whether a get/describe kind argument names Secrets: secret, secrets, secret/NAME,
// secrets.v1 or a comma list holding one.
func secretKinds(arg string) bool {
	for _, k := range strings.Split(arg, ",") {
		k, _, _ = strings.Cut(k, "/")
		k, _, _ = strings.Cut(strings.ToLower(k), ".")
		if k == "secret" || k == "secrets" {
			return true
		}
	}
	return false
}

// SecretOutput rewrites a kubectl get of Secrets so values can be redacted: -o yaml becomes -o json in
// place (kubectl refuses a repeated -o), and force (a select or keep filter reads the output) adds it when no format is
// given. The bool says the output is JSON that RedactSecrets must clean; false leaves a table, which holds
// no values. An argv the parser rejects fails closed as JSON.
func SecretOutput(argv []string, force bool) ([]string, bool) {
	f, ok := kubectlOutput(argv)
	switch {
	case !ok || (f == "" && force):
		return withOutputJSON(argv), true
	case f == "yaml":
		return replaceOutput(argv, "json"), true
	case f == "json":
		return append([]string(nil), argv...), true
	}
	return append([]string(nil), argv...), false
}

// replaceOutput sets the value of the -o flag in place, in whichever spelling argv holds it.
func replaceOutput(argv []string, format string) []string {
	out := append([]string(nil), argv...)
	for i, a := range out {
		switch {
		case a == "--":
			return out
		case (a == "-o" || a == "--output") && i+1 < len(out):
			out[i+1] = format
			return out
		case strings.HasPrefix(a, "--output="):
			out[i] = "--output=" + format
			return out
		}
	}
	return out
}
