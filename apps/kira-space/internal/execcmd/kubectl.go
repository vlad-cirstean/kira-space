package execcmd

import (
	"fmt"
	"os"
	"regexp"
	"strings"

	"sigs.k8s.io/yaml"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
)

var (
	reCtx   = regexp.MustCompile(`^[A-Za-z0-9@._:/-]+$`)
	reNS    = regexp.MustCompile(`^[a-z0-9]([-a-z0-9.]*[a-z0-9])?$`)
	reSel   = regexp.MustCompile(`^[A-Za-z0-9_./=!,() -]+$`)
	reNum   = regexp.MustCompile(`^[0-9]+$`)
	reTail  = regexp.MustCompile(`^-?[0-9]+$`)
	reSince = regexp.MustCompile(`^[0-9]+[smh]$`)
	reName  = regexp.MustCompile(`^[A-Za-z0-9]([-A-Za-z0-9._:]*[A-Za-z0-9])?$`)
	reKind  = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9.,-]*$`)
	reRef   = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9.-]*/[A-Za-z0-9]([-A-Za-z0-9._:]*[A-Za-z0-9])?$`)
)

const applyManifestMax = 64 << 10

var kubectlRenderer = Renderer{
	Binary: "kubectl",
	Global: []string{"context", "namespace"},
	Flags: []Flag{
		{Long: "context", Meta: "CTX", Pattern: reCtx},
		{Long: "namespace", Short: "n", Meta: "NS", Pattern: reNS},
		{Long: "selector", Short: "l", Meta: "SEL", Pattern: reSel},
		{Long: "output", Short: "o", Meta: "FMT", Enum: []string{"wide", "yaml", "json", "name"}},
		{Long: "all-namespaces", Short: "A"},
		{Long: "container", Short: "c", Meta: "NAME", Pattern: reName},
		{Long: "tail", Meta: "N", Pattern: reTail},
		{Long: "since", Meta: "DUR", Pattern: reSince, Hide: true},
		{Long: "previous", Hide: true},
		{Long: "replicas", Meta: "N", Pattern: reNum, Hide: true},
		{Long: "dry-run", Meta: "MODE", Enum: []string{"client", "server"}, Hide: true},
		{Long: "filename", Short: "f", Meta: "FILE", Hide: true},
		{Long: "kustomize", Short: "k", Meta: "DIR", Hide: true},
	},
	Verbs: []Verb{
		{Names: []string{"get", "describe"}, Effect: Read, Args: "KIND [NAME...]", Flags: []string{"selector", "output", "all-namespaces"}, Min: 1, Max: -1},
		{Names: []string{"logs"}, Effect: Read, Args: "POD", Flags: []string{"container", "tail", "since", "previous"}, Min: 1, Max: 1},
		{Names: []string{"api-resources"}, Effect: Read, Flags: []string{"output"}, Min: 0, Max: 0},
		{Names: []string{"config"}, Subs: []string{"get-contexts", "current-context"}, Effect: Read, Flags: []string{"output"}, Min: 0, Max: 0},
		{Names: []string{"top"}, Effect: Read, Args: "pod|node [NAME]", Flags: []string{"selector", "all-namespaces"}, Min: 1, Max: 2},
		{Names: []string{"rollout"}, Subs: []string{"status", "history"}, Effect: Read, Args: "KIND/NAME", Min: 1, Max: 2},
		{Names: []string{"apply"}, Effect: Write, Args: "-f FILE|-k DIR", Flags: []string{"filename", "kustomize", "dry-run"}, Min: 0, Max: 0},
		{Names: []string{"scale"}, Effect: Write, Args: "KIND/NAME --replicas N", Flags: []string{"replicas", "dry-run"}, Min: 1, Max: 2},
		{Names: []string{"rollout"}, Subs: []string{"restart", "undo", "pause", "resume"}, Effect: Write, Args: "KIND/NAME", Min: 1, Max: 2},
		{Names: []string{"delete"}, Effect: Destructive, Args: "KIND NAME...|-f FILE", Flags: []string{"filename", "dry-run"}, Min: 0, Max: -1},
		{Names: []string{"exec"}, Effect: Write, Args: "POD -- CMD...", Flags: []string{"container"}, Min: 1, Max: 1},
	},
	Note: "Files in the worktree. exec has no -i/-t and always asks. config needs no --context. get secret -o yaml|json returns JSON with values redacted; describe secret is refused",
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
		Defaults:    Levels{Read: Allow, Write: Ask, Destructive: Ask},
	})
}

func renderKubectl(argv []string, rc RenderCtx) (Result, error) {
	r := kubectlRenderer
	args, remote := argv[1:], []string(nil)
	// Everything after `--` of `exec` is the remote command, shown verbatim.
	if len(args) > 0 {
		for i, a := range args {
			if a == "--" {
				args, remote = args[:i], args[i+1:]
				break
			}
		}
	}
	p, err := r.parseFlags(args)
	if err != nil {
		return Result{}, err
	}
	v, rest, err := r.match(p.Pos)
	if err != nil {
		return Result{}, err
	}
	if err := r.checkFlags(p, v); err != nil {
		return Result{}, err
	}
	isConfig := v.Names[0] == "config"
	ctxName, ok := p.Get("context")
	if !ok && !isConfig {
		return Result{}, r.deny("--context is required")
	}
	if ok && isConfig {
		return Result{}, r.deny("config takes no --context; get-contexts lists them")
	}
	isExec := v.Names[0] == "exec"
	if isExec && len(remote) == 0 {
		return Result{}, r.deny("exec needs a command after --")
	}
	if !isExec && remote != nil {
		return Result{}, r.deny("-- is only allowed for exec")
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
	switch v.Names[0] {
	case "config":
		if p.Pos[1] == "get-contexts" {
			res.Summary = "List kube contexts"
		} else {
			res.Summary = "Show the current kube context"
		}
	case "api-resources":
		res.Summary = "List API resource kinds"
	case "get", "describe":
		if err := checkKind(r, rest[0]); err != nil {
			return Result{}, err
		}
		if err := checkNames(r, rest[1:]); err != nil {
			return Result{}, err
		}
		if names := secretKinds(rest[0]); names {
			if p.Pos[0] == "describe" {
				return Result{}, r.deny("describe secret is not supported; get secret -o yaml|json returns the keys with values redacted")
			}
			res.Secrets = true
		}
		res.Summary = fmt.Sprintf("%s %s%s", capitalize(p.Pos[0]), strings.Join(rest, " "), where)
	case "logs":
		if err := checkRef(r, rest[0]); err != nil {
			return Result{}, err
		}
		res.Summary = fmt.Sprintf("Read logs of %s%s", rest[0], where)
		for _, l := range []string{"container", "tail", "since"} {
			if x, ok := p.Get(l); ok {
				res.Details = append(res.Details, Detail{capitalize(l), x})
			}
		}
	case "top":
		if !contains([]string{"pod", "pods", "node", "nodes"}, rest[0]) {
			return Result{}, r.deny("top supports pod or node")
		}
		if err := checkNames(r, rest[1:]); err != nil {
			return Result{}, err
		}
		res.Summary = fmt.Sprintf("Show %s usage%s", rest[0], where)
	case "rollout":
		sub := p.Pos[1]
		if err := checkTarget(r, rest); err != nil {
			return Result{}, err
		}
		res.Summary = fmt.Sprintf("%s rollout of %s%s", capitalize(sub), strings.ReplaceAll(strings.Join(rest, " "), "/", " "), where)
	case "scale":
		n, ok := p.Get("replicas")
		if !ok {
			return Result{}, r.deny("scale needs --replicas N")
		}
		if err := checkTarget(r, rest); err != nil {
			return Result{}, err
		}
		res.Summary = fmt.Sprintf("Scale %s to %s%s", strings.ReplaceAll(strings.Join(rest, " "), "/", " "), n, where)
		res.Details = append(res.Details, Detail{"Replicas", n})
	case "delete":
		if err := renderDelete(r, p, rc, rest, where, &res); err != nil {
			return Result{}, err
		}
	case "apply":
		if err := renderApply(r, p, rc, where, &res); err != nil {
			return Result{}, err
		}
	case "exec":
		if err := checkRef(r, rest[0]); err != nil {
			return Result{}, err
		}
		res.Summary = fmt.Sprintf("Run command in pod %s%s", rest[0], where)
		res.Prompt = true
		res.Details = append(res.Details, Detail{"Command", strings.Join(remote, " ")})
		if c, ok := p.Get("container"); ok {
			res.Details = append(res.Details, Detail{"Container", c})
		}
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

func renderDelete(r Renderer, p Parsed, rc RenderCtx, rest []string, where string, res *Result) error {
	if f, ok := p.Get("filename"); ok {
		if len(rest) > 0 {
			return r.deny("delete -f takes no names")
		}
		if _, err := fileArg(r, f, rc); err != nil {
			return err
		}
		res.Summary = fmt.Sprintf("Delete resources in %s%s", f, where)
		res.Details = append(res.Details, Detail{"File", f})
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
	k, hasK := p.Get("kustomize")
	if hasF == hasK {
		return r.deny("apply needs exactly one of -f FILE or -k DIR")
	}
	path := f
	label := "File"
	if hasK {
		path, label = k, "Directory"
	}
	abs, err := fileArg(r, path, rc)
	if err != nil {
		return err
	}
	res.Summary = fmt.Sprintf("Apply %s%s", path, where)
	res.Details = append(res.Details, Detail{label, path})
	if hasF {
		if kinds := manifestKinds(abs); kinds != "" {
			res.Details = append(res.Details, Detail{"Resources", kinds})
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

// manifestKinds lists "Kind/name" of each document in a small manifest file; empty on any problem.
func manifestKinds(abs string) string {
	st, err := os.Stat(abs)
	if err != nil || !st.Mode().IsRegular() || st.Size() > applyManifestMax {
		return ""
	}
	b, err := os.ReadFile(abs)
	if err != nil {
		return ""
	}
	var out []string
	for _, doc := range strings.Split(string(b), "\n---") {
		var m struct {
			Kind     string `json:"kind"`
			Metadata struct {
				Name string `json:"name"`
			} `json:"metadata"`
		}
		if yaml.Unmarshal([]byte(doc), &m) != nil || m.Kind == "" {
			continue
		}
		out = append(out, m.Kind+"/"+m.Metadata.Name)
	}
	return strings.Join(out, ", ")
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
	for _, a := range argv {
		if a == "--" {
			break
		}
		if a == "--output" || strings.HasPrefix(a, "--output=") || strings.HasPrefix(a, "-o") {
			return argv, false
		}
	}
	return append(append([]string(nil), argv...), "-o", "json"), true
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

// SecretOutput rewrites a kubectl get of Secrets so values can be redacted: -o yaml becomes -o json,
// and force (a select or keep filter reads the output) adds -o json when no format is given. The bool
// says the output is JSON that RedactSecrets must clean; false leaves a table, which holds no values.
func SecretOutput(argv []string, force bool) ([]string, bool) {
	out := append([]string(nil), argv...)
	for i, a := range out {
		if a == "--" {
			break
		}
		switch {
		case (a == "-o" || a == "--output") && i+1 < len(out):
			switch out[i+1] {
			case "yaml":
				out[i+1] = "json"
				return out, true
			case "json":
				return out, true
			}
			return out, false
		case strings.HasPrefix(a, "--output=") || (strings.HasPrefix(a, "-o") && len(a) > 2):
			switch strings.TrimPrefix(strings.TrimPrefix(strings.TrimPrefix(a, "--output="), "-o"), "=") {
			case "yaml":
				out[i] = "--output=json"
				return out, true
			case "json":
				return out, true
			}
			return out, false
		}
	}
	if force {
		return append(out, "-o", "json"), true
	}
	return out, false
}
