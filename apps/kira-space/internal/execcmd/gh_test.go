package execcmd

import (
	"errors"
	"strings"
	"testing"
)

func ghRender(t *testing.T, line string) (Result, error) {
	t.Helper()
	s, err := Parse(line, "")
	if err != nil {
		t.Fatal(err)
	}
	return renderGh(s.Stages[0][0].Argv, RenderCtx{})
}

func TestGhTargets(t *testing.T) {
	for line, want := range map[string]string{
		"gh pr list -R acme/api --json number,title":              "github.com/acme/api",
		"gh pr list --repo ghe.corp.example/acme/api":             "ghe.corp.example/acme/api",
		"gh -R acme/api pr view 12":                               "github.com/acme/api",
		"gh pr -R acme/api list":                                  "github.com/acme/api",
		"gh api repos/acme/api/pulls/1 --hostname ghe.example.io": "ghe.example.io/acme/api",
		"gh api user": "github.com",
		"gh api '/repos/acme/api/issues?state=open' --paginate": "github.com/acme/api",
	} {
		res, err := ghRender(t, line)
		if err != nil || res.RuleTarget() != want {
			t.Errorf("%q: target %q, %v; want %q", line, res.RuleTarget(), err, want)
		}
	}
}

func TestGhAPIMethodAndRefusals(t *testing.T) {
	res, err := ghRender(t, "gh api -X DELETE repos/acme/api/git/refs/heads/x")
	if err != nil || res.Effect != Destructive || res.Summary != "API DELETE repos/acme/api/git/refs/heads/x" {
		t.Fatalf("%+v %v", res, err)
	}
	res, err = ghRender(t, "gh api -X POST repos/acme/api/issues -f title=x")
	if err != nil || res.Effect != Write {
		t.Fatalf("POST: %+v %v", res, err)
	}
	for line, want := range map[string]string{
		"gh api graphql -f query=x":                       "graphql",
		"gh api repos/acme/api/issues -f a=b":             "needs -X METHOD",
		"gh api repos/{owner}/{repo}/pulls":               "placeholders",
		"gh api repos/acme/api/issues --input f":          "unknown flag --input",
		"gh api -X POST repos/acme/api/issues -F a=@file": "read a file",
		"gh api repos/acme/api/issues -H 'X: y'":          "unknown flag",
		"gh api repos/acme/api/../../user":                "not accepted",
		"gh api https://api.github.com/user":              "not accepted",
		"gh api -X DELETE repos/acme/api":                 "repository itself",
		"gh api -X PUT repos/acme/api/collaborators/u":    "collaborators",
		"gh api -X POST user/repos":                       "only under repos",
		"gh api repos/acme/api/issues --paginate -X POST": "--paginate needs GET",
		"gh pr list":                          "-R is required",
		"gh pr merge 12 -R acme/api":          "needs one of --merge",
		"gh pr merge 12 --admin -R acme/api":  "unknown flag --admin",
		"gh pr comment main -b x -R acme/api": "needs a number",
		"gh repo delete acme/api":             "not supported",
		"gh release create v1 -R acme/api":    "not supported",
		"gh pr list -R acme/api --jq .":       "unknown flag --jq",
		"gh pr list -R acme/api --json 'a b'": "not accepted",
	} {
		_, err := ghRender(t, line)
		var rf *Refusal
		if !errors.As(err, &rf) || !rf.Escapable || !strings.Contains(rf.Msg, want) {
			t.Errorf("%q: %v, want %q", line, err, want)
		}
	}
}

func TestGhCredentialVerbs(t *testing.T) {
	for _, line := range []string{"gh auth token", "gh auth status", "gh config get oauth_token", "gh -R acme/api auth login"} {
		_, err := ghRender(t, line)
		var rf *Refusal
		if !errors.As(err, &rf) || rf.Escapable || rf.Code != "credential" {
			t.Errorf("%q: %v", line, err)
		}
	}
}

func TestGhEffects(t *testing.T) {
	for line, eff := range map[string]Effect{
		"gh pr list -R acme/api -s all -L 5":           Read,
		"gh run view 5 --log-failed -R acme/api":       Read,
		"gh pr comment 12 -b hi -R acme/api":           Write,
		"gh pr review 12 --approve -R acme/api":        Write,
		"gh workflow run ci.yml -r main -f a=b -R a/b": Write,
		"gh pr merge 12 --squash -d -R acme/api":       Destructive,
		"gh issue delete 3 --yes -R acme/api":          Destructive,
	} {
		res, err := ghRender(t, line)
		if err != nil || res.Effect != eff {
			t.Errorf("%q: %v %v", line, res.Effect, err)
		}
	}
}
