package execcmd

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func dockerRender(t *testing.T, wt, line string) (Result, error) {
	t.Helper()
	s, err := Parse(line, wt)
	if err != nil {
		t.Fatal(err)
	}
	return renderDocker(s.Stages[0][0].Argv, RenderCtx{Worktree: wt})
}

func detail(res Result, label string) string {
	for _, d := range res.Details {
		if d.Label == label {
			return d.Value
		}
	}
	return ""
}

func TestDockerRunKeepsCommandFlags(t *testing.T) {
	wt := t.TempDir()
	if err := os.Mkdir(filepath.Join(wt, "data"), 0o755); err != nil {
		t.Fatal(err)
	}
	res, err := dockerRender(t, wt, "docker --context colima run --rm -v ./data:/data:ro -v cache:/c -p 127.0.0.1:8080:80/tcp -e A=1 alpine ls -la /data")
	if err != nil {
		t.Fatal(err)
	}
	if !res.Prompt || res.Effect != Write || res.Context != "colima" || res.Verb != "run" {
		t.Fatalf("%+v", res)
	}
	if got := detail(res, "Command"); got != "ls -la /data" {
		t.Fatalf("command %q", got)
	}
	if got := detail(res, "Mounts"); got != "./data -> /data (ro), cache -> /c" {
		t.Fatalf("mounts %q", got)
	}
	if detail(res, "Env") != "A" || detail(res, "Ports") != "127.0.0.1:8080:80/tcp" {
		t.Fatalf("%+v", res.Details)
	}
	ex, err := dockerRender(t, wt, "docker --context colima exec -u root web sh -c 'id; ls'")
	if err != nil || !ex.Prompt || detail(ex, "Command") != "sh -c id; ls" {
		t.Fatalf("%+v %v", ex, err)
	}
}

func TestDockerRefusals(t *testing.T) {
	wt := t.TempDir()
	for line, want := range map[string]string{
		"docker ps": "--context is required",
		"docker --context c run -v /var/run/docker.sock:/s a": "outside the worktree",
		"docker --context c run -v /:/h a":                    "outside the worktree",
		"docker --context c run --privileged a":               "unknown flag --privileged",
		"docker --context c run --network host a":             "--network host",
		"docker --context c logs web":                         "--tail",
		"docker --context c logs web --tail 99999":            "--tail",
		"docker --context c stats":                            "--no-stream",
		"docker --context c system prune":                     "prune needs -f",
		"docker --context c rm":                               "wrong number",
		"docker --context c push img":                         "not supported",
		"docker --context c build github.com/a/b":             "not stdin or a URL",
	} {
		_, err := dockerRender(t, wt, line)
		var rf *Refusal
		if !errors.As(err, &rf) || !rf.Escapable || !strings.Contains(rf.Msg, want) {
			t.Errorf("%q: %v, want %q", line, err, want)
		}
	}
}

func TestDockerCredentialVerbs(t *testing.T) {
	for _, line := range []string{"docker login", "docker --context c logout", "docker context export x", "docker context import x f"} {
		_, err := dockerRender(t, "", line)
		var rf *Refusal
		if !errors.As(err, &rf) || rf.Escapable || rf.Code != "credential" {
			t.Errorf("%q: %v", line, err)
		}
	}
}

func TestDockerEffects(t *testing.T) {
	for line, eff := range map[string]Effect{
		"docker --context c ps -a -f status=running --format json": Read,
		"docker --context c volume ls":                             Read,
		"docker context ls":                                        Read,
		"docker --context c stop a b":                              Write,
		"docker --context c network create n":                      Write,
		"docker --context c rm -f -v web":                          Destructive,
		"docker --context c system prune -f -a --volumes":          Destructive,
	} {
		res, err := dockerRender(t, "", line)
		if err != nil || res.Effect != eff {
			t.Errorf("%q: %v %v", line, res.Effect, err)
		}
	}
	res, _ := dockerRender(t, "", "docker --context c rm -f web")
	if detail(res, "Force") == "" {
		t.Fatal("no Force detail")
	}
	res, _ = dockerRender(t, "", "docker --context c system prune -f -a --volumes")
	if !strings.Contains(res.Summary, "all unused images") || !strings.Contains(res.Summary, "volumes") {
		t.Fatal(res.Summary)
	}
}
