package execcmd

import (
	"regexp"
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
	reAbsPath    = regexp.MustCompile(`^/[^\x00\n]*$`)
	reUser       = regexp.MustCompile(`^[A-Za-z0-9_.:-]+$`)
	rePlatform   = regexp.MustCompile(`^[a-z0-9/._-]+$`)
	reBuildArg   = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*=[^\n]*$`)
	rePort       = regexp.MustCompile(`^(([0-9]{1,3}\.){3}[0-9]{1,3}:)?([0-9]{1,5}(-[0-9]{1,5})?:)?[0-9]{1,5}(-[0-9]{1,5})?(/(tcp|udp))?$`)
)

var posContainer = []string{"container"}

var dockerRenderer = Renderer{
	Binary: "docker",
	Global: []string{"context"},
	Flags: []Flag{
		{Long: "context", Meta: "CTX", Pattern: reCtx, Field: FieldNone},
		{Long: "filter", Short: "f", Meta: "K=V", Pattern: reFilter, Repeat: true, Rank: RankTarget},
		{Long: "format", Meta: "FMT", Enum: []string{"table", "json"}, Rank: RankOutput},
		{Long: "last", Short: "n", Meta: "N", Pattern: reNum, Rank: RankOutput},
		{Long: "tail", Meta: "N", Pattern: reLogTail, Rank: RankOutput},
		{Long: "timestamps", Short: "t", Rank: RankOutput},
		{Long: "since", Meta: "DUR", Pattern: reSince, Rank: RankOutput},
		{Long: "type", Meta: "T", Enum: []string{"container", "image", "volume", "network"}, Rank: RankTarget},
		{Long: "no-stream", Rank: RankOutput},
		{Long: "force", Short: "f", Rank: RankEffect},
		{Long: "all", Short: "a", Rank: RankTarget},
		{Long: "volumes", Short: "v", Field: "removeVolumes", Rank: RankEffect},
		{Long: "rm", Field: "autoRemove", Rank: RankMisc},
		{Long: "detach", Short: "d", Rank: RankMisc},
		{Long: "name", Meta: "N", Pattern: reDockerName, Rank: RankInput},
		{Long: "publish", Short: "p", Meta: "PORT", Pattern: rePort, Repeat: true, Field: "ports", Shape: ShapePort, Rank: RankEnv},
		{Long: "env", Short: "e", Meta: "K=V", Pattern: reEnvKV, Repeat: true, Shape: ShapeKV, Rank: RankEnv},
		{Long: "volume", Short: "v", Meta: "SRC:DST[:ro]", Repeat: true, Shape: ShapeMount, Field: "mounts", Rank: RankStorage},
		{Long: "network", Meta: "NAME", Pattern: reDockerName, Rank: RankEnv},
		{Long: "workdir", Short: "w", Meta: "DIR", Pattern: reAbsPath, Shape: ShapePath, Rank: RankEnv},
		{Long: "user", Short: "u", Meta: "USER", Pattern: reUser, Rank: RankEnv},
		{Long: "platform", Meta: "P", Pattern: rePlatform, Rank: RankEnv},
		{Long: "pull", Meta: "MODE", Enum: []string{"missing", "always", "never"}, Rank: RankMisc},
		{Long: "tag", Short: "t", Meta: "TAG", Pattern: reImage, Repeat: true, Field: "tags", Rank: RankInput},
		{Long: "file", Short: "f", Meta: "FILE", Shape: ShapePath, Field: "dockerfile", Rank: RankInput},
		{Long: "build-arg", Meta: "K=V", Pattern: reBuildArg, Repeat: true, Shape: ShapeKV, Rank: RankEnv},
		{Long: "target", Meta: "T", Pattern: reDockerName, Field: "buildTarget", Rank: RankInput},
		{Long: "no-cache", Rank: RankMisc},
	},
	Verbs: []Verb{
		{Names: []string{"ps"}, Effect: Read, Flags: []string{"all", "last", "format", "filter"}, Max: 0},
		{Names: []string{"images"}, Effect: Read, Flags: []string{"all", "format", "filter"}, Max: 0},
		{Names: []string{"logs"}, Effect: Read, Args: "CONTAINER", Pos: posContainer, Flags: []string{"tail", "timestamps", "since"}, Need: [][]string{{"tail"}}, Min: 1, Max: 1},
		{Names: []string{"inspect"}, Effect: Read, Args: "NAME...", Pos: []string{"name"}, Flags: []string{"type", "format"}, Min: 1, Max: -1},
		{Names: []string{"top", "port"}, Effect: Read, Args: "CONTAINER", Pos: posContainer, Min: 1, Max: 1},
		{Names: []string{"stats"}, Effect: Read, Args: "[CONTAINER...]", Pos: posContainer, Flags: []string{"no-stream", "all"}, Need: [][]string{{"no-stream"}}, Min: 0, Max: -1},
		{Names: []string{"info", "version"}, Effect: Read, Max: 0},
		{Names: []string{"volume", "network"}, Subs: []string{"ls", "inspect"}, Effect: Read, Args: "[NAME...]", Pos: []string{"name"}, Min: 0, Max: -1},
		{Names: []string{"image"}, Subs: []string{"ls", "inspect", "history"}, Effect: Read, Args: "[NAME...]", Pos: []string{"image"}, Min: 0, Max: -1},
		{Names: []string{"context"}, Subs: []string{"ls", "show"}, Effect: Read, Max: 0},
		{Names: []string{"start", "stop", "restart"}, Effect: Write, Args: "CONTAINER...", Pos: posContainer, Min: 1, Max: -1},
		{Names: []string{"pull"}, Effect: Write, Args: "IMAGE", Pos: []string{"image"}, Flags: []string{"platform"}, Min: 1, Max: 1},
		{Names: []string{"tag"}, Effect: Write, Args: "SRC DST", Pos: []string{"image", "newTag"}, Min: 2, Max: 2},
		{Names: []string{"build"}, Effect: Write, Args: "DIR", Pos: []string{"buildContext"}, PathArgs: true, Flags: []string{"tag", "file", "build-arg", "target", "platform", "no-cache"}, Min: 1, Max: 1},
		{Names: []string{"volume", "network"}, Subs: []string{"create"}, Effect: Write, Args: "NAME", Pos: []string{"name"}, Min: 1, Max: 1},
		{Names: []string{"run"}, Effect: Write, Args: "IMAGE [CMD...]", Pos: []string{"image"}, Inner: true,
			Flags: []string{"rm", "detach", "name", "env", "volume", "publish", "network", "workdir", "user", "platform", "pull"}, Min: 1, Max: 1},
		{Names: []string{"exec"}, Effect: Write, Args: "CONTAINER CMD...", Pos: posContainer, Inner: true, Flags: []string{"workdir", "user", "env"}, Min: 1, Max: 1},
		{Names: []string{"rm"}, Effect: Destructive, Args: "CONTAINER...", Pos: posContainer, Flags: []string{"force", "volumes"}, Min: 1, Max: -1},
		{Names: []string{"rmi"}, Effect: Destructive, Args: "IMAGE...", Pos: []string{"image"}, Flags: []string{"force"}, Min: 1, Max: -1},
		{Names: []string{"kill"}, Effect: Destructive, Args: "CONTAINER...", Pos: posContainer, Min: 1, Max: -1},
		{Names: []string{"volume", "network"}, Subs: []string{"rm"}, Effect: Destructive, Args: "NAME...", Pos: []string{"name"}, Min: 1, Max: -1},
		{Names: []string{"system"}, Subs: []string{"prune"}, Effect: Destructive, Flags: []string{"force", "all", "volumes"}, Need: [][]string{{"force"}}, Max: 0},
		{Names: []string{"image"}, Subs: []string{"prune"}, Effect: Destructive, Flags: []string{"force", "all"}, Need: [][]string{{"force"}}, Max: 0},
		{Names: []string{"volume", "network"}, Subs: []string{"prune"}, Effect: Destructive, Flags: []string{"force"}, Need: [][]string{{"force"}}, Max: 0},
	},
	Notes:        dockerNotes,
	OutsideNotes: dockerOutsideNotes,
	Split:        true,
	Note:         "--tail 1 to 10000. Worktree paths only. run and exec always ask",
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
	res, err := renderDockerCall(r, sp, argv, rc)
	return res, r.withForm(sp.Verb, err)
}

// renderDockerCall renders the call after its verb matched, so every refusal can quote that verb.
func renderDockerCall(r Renderer, sp verbSplit, argv []string, rc RenderCtx) (Result, error) {
	var err error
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
	if err := renderDockerVerb(r, strings.TrimSpace(sp.Word+" "+sp.Sub), p, args, cmd, rc, &res); err != nil {
		return Result{}, err
	}
	return res, nil
}

// dockerNameVerbs maps the verbs that check their args against one name pattern.
var dockerNameVerbs = map[string]*regexp.Regexp{
	"inspect":        reImage,
	"top":            reDockerName,
	"port":           reDockerName,
	"start":          reDockerName,
	"stop":           reDockerName,
	"restart":        reDockerName,
	"kill":           reDockerName,
	"pull":           reImage,
	"tag":            reImage,
	"volume create":  reDockerName,
	"network create": reDockerName,
	"volume rm":      reDockerName,
	"network rm":     reDockerName,
}

// dockerNoArgs are the verbs that take no checked argument.
var dockerNoArgs = map[string]bool{"images": true, "info": true, "version": true, "context ls": true, "context show": true}

func renderDockerVerb(r Renderer, key string, p Parsed, args, cmd []string, rc RenderCtx, res *Result) error {
	if dockerNoArgs[key] {
		return nil
	}
	if re, ok := dockerNameVerbs[key]; ok {
		return checkDockerNames(r, re, args)
	}
	switch key {
	case "ps":
	case "logs":
		return checkDockerNames(r, reDockerName, args)
	case "stats":
		return checkDockerNames(r, reDockerName, args)
	case "volume ls", "network ls", "volume inspect", "network inspect", "image ls", "image inspect", "image history":
		return checkDockerResource(r, key, args)
	case "build":
		return checkDockerBuild(r, p, args[0], rc)
	case "run":
		return renderDockerRun(r, p, args[0], rc, res)
	case "exec":
		return renderDockerExec(r, args, cmd, res)
	case "rm", "rmi":
		re := reDockerName
		if key == "rmi" {
			re = reImage
		}
		return checkDockerNames(r, re, args)
	case "system prune", "image prune", "volume prune", "network prune":
	default:
		return r.deny("subcommand %q is not supported", key)
	}
	return nil
}

// checkDockerResource checks `<volume|network|image> <ls|inspect|history>`.
func checkDockerResource(r Renderer, key string, args []string) error {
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
	return checkDockerNames(r, re, args)
}

func renderDockerExec(r Renderer, args, cmd []string, res *Result) error {
	if err := checkDockerNames(r, reDockerName, args); err != nil {
		return err
	}
	if len(cmd) == 0 {
		return r.deny("exec needs a command after the container")
	}
	res.Prompt = true
	return nil
}

func checkDockerNames(r Renderer, re *regexp.Regexp, names []string) error {
	for _, n := range names {
		if !re.MatchString(n) {
			return r.deny("name %q is not accepted", n)
		}
	}
	return nil
}

func checkDockerBuild(r Renderer, p Parsed, dir string, rc RenderCtx) error {
	abs, err := worktreePath(r, "build context", dir, rc)
	if err != nil {
		return err
	}
	if st, serr := fileservice.Host().Stat(abs); serr != nil || !st.Dir {
		return r.deny("build context %q is not a directory in the worktree", dir)
	}
	if f, ok := p.Get("file"); ok {
		if _, err := worktreePath(r, "-f", f, rc); err != nil {
			return err
		}
	}
	return nil
}

func renderDockerRun(r Renderer, p Parsed, image string, rc RenderCtx, res *Result) error {
	if !reImage.MatchString(image) {
		return r.deny("image %q is not accepted", image)
	}
	res.Prompt = true
	for _, spec := range p.All("volume") {
		if err := checkDockerMount(r, spec, rc); err != nil {
			return err
		}
	}
	if n, ok := p.Get("network"); ok && n == "host" {
		return r.deny("--network host is not accepted")
	}
	return nil
}

// checkDockerMount checks one -v SRC:DST[:ro]: SRC a named volume or a path inside the worktree.
func checkDockerMount(r Renderer, spec string, rc RenderCtx) error {
	parts := strings.Split(spec, ":")
	if len(parts) < 2 || len(parts) > 3 {
		return r.deny("-v needs SRC:DST[:ro], got %q", spec)
	}
	src, dst := parts[0], parts[1]
	if len(parts) == 3 && parts[2] != "ro" && parts[2] != "rw" {
		return r.deny("-v mode must be ro or rw")
	}
	if !reAbsPath.MatchString(dst) {
		return r.deny("-v destination %q must be an absolute path", dst)
	}
	if strings.ContainsAny(src, "/.~") || src == "" {
		_, err := worktreePath(r, "-v source", src, rc)
		return err
	}
	if !reDockerName.MatchString(src) {
		return r.deny("-v source %q is not accepted", src)
	}
	return nil
}
