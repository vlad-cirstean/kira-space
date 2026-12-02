package execcmd

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

var (
	reDockerName = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9_.-]*$`)
	reImage      = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9_.:/@-]*$`)
	reFilter     = regexp.MustCompile(`^[A-Za-z0-9_.=!:/@,-]+$`)
	reEnvKV      = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*=`)
	reLabelKV    = regexp.MustCompile(`^[A-Za-z0-9_.-]+=[^\n]*$`)
	reAbsPath    = regexp.MustCompile(`^/[^\x00\n]*$`)
	reUser       = regexp.MustCompile(`^[A-Za-z0-9_.:-]+$`)
	rePlatform   = regexp.MustCompile(`^[a-z0-9/._-]+$`)
	reEntry      = regexp.MustCompile(`^[A-Za-z0-9_./-]+$`)
	reBuildArg   = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*=[^\n]*$`)
	rePort       = regexp.MustCompile(`^(([0-9]{1,3}\.){3}[0-9]{1,3}:)?([0-9]{1,5}(-[0-9]{1,5})?:)?[0-9]{1,5}(-[0-9]{1,5})?(/(tcp|udp))?$`)
)

const dockerPruneNeedsF = "prune needs -f; Kira asks you instead of docker"

var dockerRenderer = Renderer{
	Binary: "docker",
	Global: []string{"context"},
	Flags: []Flag{
		{Long: "context", Meta: "CTX", Pattern: reCtx, Role: RoleTarget},
		{Long: "all", Short: "a", Hide: true},
		{Long: "filter", Short: "f", Meta: "FILTER", Pattern: reFilter, Repeat: true, Role: RoleTarget},
		{Long: "format", Meta: "FMT", Enum: []string{"json"}, Hide: true, Role: RoleOutput},
		{Long: "last", Short: "n", Meta: "N", Pattern: reNum, Hide: true, Role: RoleOutput},
		{Long: "tail", Meta: "N", Pattern: reNum, Role: RoleOutput},
		{Long: "timestamps", Short: "t", Hide: true, Role: RoleOutput},
		{Long: "since", Meta: "DUR", Pattern: reSince, Hide: true, Role: RoleOutput},
		{Long: "type", Meta: "T", Enum: []string{"container", "image", "volume", "network"}, Hide: true, Role: RoleOutput},
		{Long: "no-stream", Role: RoleOutput},
		{Long: "force", Short: "f"},
		{Long: "volumes", Short: "v", Hide: true},
		{Long: "rm"},
		{Long: "detach", Short: "d", Hide: true},
		{Long: "name", Meta: "N", Pattern: reDockerName, Hide: true, Role: RoleTarget},
		{Long: "publish", Short: "p", Meta: "PORT", Pattern: rePort, Repeat: true},
		{Long: "env", Short: "e", Meta: "K=V", Pattern: reEnvKV, Repeat: true, Shape: ShapeKV},
		{Long: "volume", Short: "v", Meta: "SRC:DST[:ro]", Repeat: true, Shape: ShapeMount},
		{Long: "network", Meta: "NAME", Pattern: reDockerName, Hide: true},
		{Long: "workdir", Short: "w", Meta: "DIR", Pattern: reAbsPath, Hide: true, Shape: ShapePath},
		{Long: "user", Short: "u", Meta: "USER", Pattern: reUser, Hide: true},
		{Long: "entrypoint", Meta: "CMD", Pattern: reEntry, Hide: true},
		{Long: "platform", Meta: "P", Pattern: rePlatform, Hide: true},
		{Long: "pull", Meta: "MODE", Enum: []string{"missing", "always", "never"}, Hide: true},
		{Long: "label", Short: "l", Meta: "K=V", Pattern: reLabelKV, Repeat: true, Hide: true, Shape: ShapeKV},
		{Long: "tag", Short: "t", Meta: "TAG", Pattern: reImage, Repeat: true},
		{Long: "file", Short: "f", Meta: "FILE", Hide: true, Shape: ShapePath},
		{Long: "build-arg", Meta: "K=V", Pattern: reBuildArg, Repeat: true, Hide: true, Shape: ShapeKV},
		{Long: "target", Meta: "T", Pattern: reDockerName, Hide: true},
		{Long: "no-cache", Hide: true},
	},
	Verbs: []Verb{
		{Names: []string{"ps"}, Effect: Read, Flags: []string{"all", "filter", "format", "last"}, Max: 0},
		{Names: []string{"images"}, Effect: Read, Flags: []string{"format"}, Max: 0},
		{Names: []string{"logs"}, Effect: Read, Args: "CONTAINER", Flags: []string{"tail", "timestamps", "since"}, Min: 1, Max: 1},
		{Names: []string{"inspect"}, Effect: Read, Args: "NAME...", Flags: []string{"type"}, Min: 1, Max: -1},
		{Names: []string{"top", "port"}, Effect: Read, Args: "CONTAINER", Min: 1, Max: 1},
		{Names: []string{"stats"}, Effect: Read, Args: "[CONTAINER...]", Flags: []string{"no-stream"}, Min: 0, Max: -1},
		{Names: []string{"info", "version"}, Effect: Read, Max: 0},
		{Names: []string{"volume", "network"}, Subs: []string{"ls", "inspect"}, Effect: Read, Args: "[NAME...]", Min: 0, Max: -1},
		{Names: []string{"image"}, Subs: []string{"ls", "inspect", "history"}, Effect: Read, Args: "[NAME...]", Min: 0, Max: -1},
		{Names: []string{"context"}, Subs: []string{"ls", "show"}, Effect: Read, Max: 0},
		{Names: []string{"start", "stop", "restart"}, Effect: Write, Args: "CONTAINER...", Min: 1, Max: -1},
		{Names: []string{"pull"}, Effect: Write, Args: "IMAGE", Flags: []string{"platform"}, Min: 1, Max: 1},
		{Names: []string{"tag"}, Effect: Write, Args: "SRC DST", Min: 2, Max: 2},
		{Names: []string{"build"}, Effect: Write, Args: "DIR", PathArgs: true, Flags: []string{"tag", "file", "build-arg", "target", "platform", "no-cache"}, Min: 1, Max: 1},
		{Names: []string{"volume", "network"}, Subs: []string{"create"}, Effect: Write, Args: "NAME", Min: 1, Max: 1},
		{Names: []string{"run"}, Effect: Write, Args: "IMAGE [CMD...]", Inner: true,
			Flags: []string{"detach", "rm", "name", "publish", "env", "volume", "network", "workdir", "user", "entrypoint", "platform", "pull", "label"}, Min: 1, Max: 1},
		{Names: []string{"exec"}, Effect: Write, Args: "CONTAINER CMD...", Inner: true, Flags: []string{"user", "workdir", "env"}, Min: 1, Max: 1},
		{Names: []string{"rm"}, Effect: Destructive, Args: "CONTAINER...", Flags: []string{"force", "volumes"}, Min: 1, Max: -1},
		{Names: []string{"rmi"}, Effect: Destructive, Args: "IMAGE...", Flags: []string{"force"}, Min: 1, Max: -1},
		{Names: []string{"kill"}, Effect: Destructive, Args: "CONTAINER...", Min: 1, Max: -1},
		{Names: []string{"volume", "network"}, Subs: []string{"rm"}, Effect: Destructive, Args: "NAME...", Min: 1, Max: -1},
		{Names: []string{"system", "image", "volume", "network"}, Subs: []string{"prune"}, Effect: Destructive, Flags: []string{"force", "all", "volumes"}, Max: 0},
	},
	Notes:        dockerNotes,
	OutsideNotes: dockerOutsideNotes,
	Split:        true,
	Note:         "Needs logs --tail, stats --no-stream, prune -f. Worktree paths only. run and exec always ask",
}

func init() {
	dockerRenderer.Render = renderDocker
	Register(Entry{
		Renderer: dockerRenderer,
		Label:    "docker",
		Setup: clisetup.Setup{
			DocsURL: "https://docs.docker.com/get-started/get-docker/",
			Steps: []clisetup.Step{
				{Purpose: clisetup.PurposeInstall, OS: "darwin", Command: "brew install docker"},
				{Purpose: clisetup.PurposeInstall, OS: "linux", Command: "sudo snap install docker"},
				{Purpose: clisetup.PurposeInstall, OS: "windows", Command: "winget install -e --id Docker.DockerDesktop"},
				{Purpose: clisetup.PurposeCheck, Command: "docker --version"},
			},
		},
		VersionArgs: []string{"--version"},
		Target:      TargetName,
		TargetLabel: "Docker context",
		Defaults:    Levels{Read: Allow, Write: Ask, Destructive: Ask},
		PassEnv:     []string{"DOCKER_HOST", "DOCKER_CONFIG", "DOCKER_CERT_PATH", "DOCKER_TLS_VERIFY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"},
		Timeout:     10 * time.Minute,
	})
}

func renderDocker(argv []string, rc RenderCtx) (Result, error) {
	r := dockerRenderer
	if err := noTemplates(r, argv); err != nil {
		return Result{}, err
	}
	sp, err := r.split(argv[1:], func(word, sub string) error {
		if word == "login" || word == "logout" {
			return credential("docker", "docker "+word)
		}
		if word == "context" && (sub == "export" || sub == "import") {
			return credential("docker", "docker context "+sub)
		}
		return nil
	})
	if err != nil {
		return Result{}, err
	}
	vr := r.forVerb(sp.Verb)
	var p Parsed
	var cmd []string
	if sp.Verb.Inner {
		p, cmd, err = vr.parseUntil(sp.Rest, 1)
	} else {
		p, err = vr.parseFlags(sp.Rest)
	}
	if err != nil {
		return Result{}, err
	}
	p, args, err := r.finish(sp, p)
	if err != nil {
		return Result{}, err
	}
	ctxName, hasCtx := p.Get("context")
	if !hasCtx && sp.Word != "context" {
		return Result{}, r.deny("--context is required")
	}
	res := Result{Binary: "docker", Verb: sp.Word, Effect: sp.Verb.Effect, Argv: argv, Context: ctxName}
	if hasCtx {
		res.Details = append(res.Details, Detail{"Context", ctxName})
	}
	if err := renderDockerVerb(r, strings.TrimSpace(sp.Word+" "+sp.Sub), p, args, cmd, rc, &res); err != nil {
		return Result{}, err
	}
	return res, nil
}

// dockerNameVerb is a verb that checks its args against re, then summarises them.
type dockerNameVerb struct {
	re      *regexp.Regexp
	summary func(key string, args []string) string
}

func dockerWords(prefix string) func(string, []string) string {
	return func(_ string, args []string) string { return prefix + strings.Join(args, " ") }
}

func dockerKeyWords(key string, args []string) string {
	return capitalize(key) + " " + strings.Join(args, " ")
}

func dockerKindWords(verb, suffix string) func(string, []string) string {
	return func(key string, args []string) string {
		return verb + strings.Fields(key)[0] + suffix + strings.Join(args, " ")
	}
}

var dockerNameVerbs = map[string]dockerNameVerb{
	"inspect": {reImage, dockerWords("Inspect ")},
	"top":     {reDockerName, dockerWords("Show processes of ")},
	"port":    {reDockerName, dockerWords("Show ports of ")},
	"start":   {reDockerName, dockerKeyWords},
	"stop":    {reDockerName, dockerKeyWords},
	"restart": {reDockerName, dockerKeyWords},
	"kill":    {reDockerName, dockerKeyWords},
	"pull":    {reImage, dockerWords("Pull ")},
	"tag": {reImage, func(_ string, args []string) string {
		return fmt.Sprintf("Tag %s as %s", args[0], args[1])
	}},
	"volume create":  {reDockerName, dockerKindWords("Create ", " ")},
	"network create": {reDockerName, dockerKindWords("Create ", " ")},
	"volume rm":      {reDockerName, dockerKindWords("Remove ", "s ")},
	"network rm":     {reDockerName, dockerKindWords("Remove ", "s ")},
}

// dockerStaticSummary covers the verbs that take no checked argument.
var dockerStaticSummary = map[string]string{
	"images":       "List images",
	"info":         "Show docker info",
	"version":      "Show docker version",
	"context ls":   "List docker contexts",
	"context show": "Show current docker context",
}

func renderDockerVerb(r Renderer, key string, p Parsed, args, cmd []string, rc RenderCtx, res *Result) error {
	if s, ok := dockerStaticSummary[key]; ok {
		res.Summary = s
		return nil
	}
	if v, ok := dockerNameVerbs[key]; ok {
		if err := checkDockerNames(r, v.re, args); err != nil {
			return err
		}
		res.Summary = v.summary(key, args)
		return nil
	}
	switch key {
	case "ps":
		res.Summary = "List containers"
		if p.Has("all") {
			res.Summary = "List all containers"
		}
	case "logs":
		return renderDockerLogs(r, p, args, res)
	case "stats":
		return renderDockerStats(r, p, args, res)
	case "volume ls", "network ls", "volume inspect", "network inspect", "image ls", "image inspect", "image history":
		return renderDockerResource(r, key, args, res)
	case "build":
		return renderDockerBuild(r, p, args[0], rc, res)
	case "run":
		return renderDockerRun(r, p, args[0], cmd, rc, res)
	case "exec":
		return renderDockerExec(r, args, cmd, res)
	case "rm", "rmi":
		return renderDockerRm(r, key, p, args, res)
	case "system prune", "image prune", "volume prune", "network prune":
		if !p.Has("force") {
			return r.deny(dockerPruneNeedsF)
		}
		res.Summary = dockerPruneSummary(key, p)
	default:
		return r.deny("subcommand %q is not supported", key)
	}
	return nil
}

func renderDockerLogs(r Renderer, p Parsed, args []string, res *Result) error {
	if err := checkDockerNames(r, reDockerName, args); err != nil {
		return err
	}
	n, _ := p.Get("tail")
	if v, err := strconv.Atoi(n); n == "" || err != nil || v < 1 || v > 10000 {
		return r.deny("logs needs --tail N, 1 to 10000")
	}
	res.Summary = "Read logs of " + strings.Join(args, " ")
	res.Details = append(res.Details, Detail{"Tail", n})
	return nil
}

func renderDockerStats(r Renderer, p Parsed, args []string, res *Result) error {
	if !p.Has("no-stream") {
		return r.deny("stats needs --no-stream")
	}
	if err := checkDockerNames(r, reDockerName, args); err != nil {
		return err
	}
	res.Summary = "Show container stats"
	if len(args) > 0 {
		res.Summary += " of " + strings.Join(args, " ")
	}
	return nil
}

// renderDockerResource renders `<volume|network|image> <ls|inspect|history>`.
func renderDockerResource(r Renderer, key string, args []string, res *Result) error {
	word, sub, _ := strings.Cut(key, " ")
	if sub == "ls" && len(args) > 0 {
		return r.deny("%s ls takes no arguments", word)
	}
	if sub != "ls" && len(args) == 0 {
		return r.deny("%s %s needs a name", word, sub)
	}
	re := reDockerName
	if word == "image" {
		re = reImage
	}
	if err := checkDockerNames(r, re, args); err != nil {
		return err
	}
	list := strings.Join(args, " ")
	switch sub {
	case "ls":
		res.Summary = "List " + word + "s"
	case "history":
		res.Summary = "Show history of " + list
	default:
		res.Summary = capitalize(sub) + " " + word + " " + list
	}
	return nil
}

func renderDockerExec(r Renderer, args, cmd []string, res *Result) error {
	if err := checkDockerNames(r, reDockerName, args); err != nil {
		return err
	}
	if len(cmd) == 0 {
		return r.deny("exec needs a command after the container")
	}
	res.Prompt = true
	res.Summary = fmt.Sprintf("Exec in %s: %s", args[0], strings.Join(cmd, " "))
	res.Details = append(res.Details, Detail{"Container", args[0]}, Detail{"Command", strings.Join(cmd, " ")})
	return nil
}

func renderDockerRm(r Renderer, key string, p Parsed, args []string, res *Result) error {
	re := reDockerName
	noun := "containers"
	if key == "rmi" {
		re, noun = reImage, "images"
	}
	if err := checkDockerNames(r, re, args); err != nil {
		return err
	}
	list := strings.Join(args, " ")
	res.Summary = "Remove " + noun + " " + list
	if p.Has("force") {
		res.Summary = "Force-remove " + noun + " " + list
		force := "removes running containers"
		if key == "rmi" {
			force = "removes images in use by stopped containers"
		}
		res.Details = append(res.Details, Detail{"Force", force})
	}
	if p.Has("volumes") {
		res.Details = append(res.Details, Detail{"Volumes", "removes anonymous volumes"})
	}
	return nil
}

func dockerPruneSummary(key string, p Parsed) string {
	all, vols := p.Has("all"), p.Has("volumes")
	switch key {
	case "system prune":
		s := "Prune stopped containers, unused networks and dangling images"
		if all {
			s = "Prune stopped containers, unused networks and all unused images"
		}
		if vols {
			s += " and volumes"
		}
		return s
	case "image prune":
		if all {
			return "Prune all unused images"
		}
		return "Prune dangling images"
	case "volume prune":
		return "Prune unused volumes"
	}
	return "Prune unused networks"
}

func checkDockerNames(r Renderer, re *regexp.Regexp, names []string) error {
	for _, n := range names {
		if !re.MatchString(n) {
			return r.deny("name %q is not accepted", n)
		}
	}
	return nil
}

func renderDockerBuild(r Renderer, p Parsed, dir string, rc RenderCtx, res *Result) error {
	abs, err := worktreePath(r, "build context", dir, rc)
	if err != nil {
		return err
	}
	if st, serr := fileservice.Host().Stat(abs); serr != nil || !st.Dir {
		return r.deny("build context %q is not a directory in the worktree", dir)
	}
	res.Summary = "Build " + dir
	res.Details = append(res.Details, Detail{"Directory", dir})
	if f, ok := p.Get("file"); ok {
		if _, err := worktreePath(r, "-f", f, rc); err != nil {
			return err
		}
		res.Details = append(res.Details, Detail{"File", f})
	}
	if tags := p.All("tag"); len(tags) > 0 {
		res.Summary += " as " + strings.Join(tags, ", ")
		res.Details = append(res.Details, Detail{"Tags", strings.Join(tags, ", ")})
	}
	if args := p.All("build-arg"); len(args) > 0 {
		res.Details = append(res.Details, Detail{"Build args", strings.Join(envNames(args), ", ")})
	}
	return nil
}

func envNames(kvs []string) []string {
	out := make([]string, len(kvs))
	for i, kv := range kvs {
		out[i], _, _ = strings.Cut(kv, "=")
	}
	return out
}

func renderDockerRun(r Renderer, p Parsed, image string, cmd []string, rc RenderCtx, res *Result) error {
	if !reImage.MatchString(image) {
		return r.deny("image %q is not accepted", image)
	}
	res.Prompt = true
	res.Summary = "Run " + image
	if len(cmd) > 0 {
		res.Summary += " " + strings.Join(cmd, " ")
	}
	add := func(label, value string) { res.Details = append(res.Details, Detail{label, value}) }
	add("Image", image)
	if len(cmd) > 0 {
		add("Command", strings.Join(cmd, " "))
	}
	var mounts []string
	for _, spec := range p.All("volume") {
		m, err := dockerMount(r, spec, rc)
		if err != nil {
			return err
		}
		mounts = append(mounts, m)
	}
	if len(mounts) > 0 {
		add("Mounts", strings.Join(mounts, ", "))
	}
	if ports := p.All("publish"); len(ports) > 0 {
		add("Ports", strings.Join(ports, ", "))
	}
	if env := p.All("env"); len(env) > 0 {
		add("Env", strings.Join(envNames(env), ", "))
	}
	if n, ok := p.Get("name"); ok {
		add("Name", n)
	}
	if n, ok := p.Get("network"); ok {
		if n == "host" {
			return r.deny("--network host is not accepted")
		}
		add("Network", n)
	}
	if p.Has("detach") {
		add("Detached", "yes")
	}
	return nil
}

// dockerMount checks one -v SRC:DST[:ro]: SRC a named volume or a path inside the worktree.
func dockerMount(r Renderer, spec string, rc RenderCtx) (string, error) {
	parts := strings.Split(spec, ":")
	if len(parts) < 2 || len(parts) > 3 {
		return "", r.deny("-v needs SRC:DST[:ro], got %q", spec)
	}
	src, dst, mode := parts[0], parts[1], ""
	if len(parts) == 3 {
		if parts[2] != "ro" && parts[2] != "rw" {
			return "", r.deny("-v mode must be ro or rw")
		}
		mode = parts[2]
	}
	if !reAbsPath.MatchString(dst) {
		return "", r.deny("-v destination %q must be an absolute path", dst)
	}
	if strings.ContainsAny(src, "/.~") || src == "" {
		if _, err := worktreePath(r, "-v source", src, rc); err != nil {
			return "", err
		}
	} else if !reDockerName.MatchString(src) {
		return "", r.deny("-v source %q is not accepted", src)
	}
	out := src + " -> " + dst
	if mode == "ro" {
		out += " (ro)"
	}
	return out, nil
}
