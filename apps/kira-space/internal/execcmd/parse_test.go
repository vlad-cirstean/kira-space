package execcmd

import (
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

func TestParseRefusals(t *testing.T) {
	wt := t.TempDir()
	cases := []struct{ name, src, code string }{
		{"cmd subst", "kubectl get pods $(cat x)", "cmd_subst"},
		{"backtick", "kubectl get `id`", "cmd_subst"},
		{"proc subst", "cat <(ls)", "syntax"},
		{"arith", "echo $((1+1))", "arith"},
		{"param", "kubectl get $X", "param_exp"},
		{"param in dquote", `kubectl get "$X"`, "param_exp"},
		{"subshell", "(kubectl get pods)", "subshell"},
		{"block", "{ kubectl get pods; }", "block"},
		{"if", "if true; then ls; fi", "compound"},
		{"loop", "for i in a; do ls; done", "compound"},
		{"function", "f() { ls; }", "compound"},
		{"background", "kubectl get pods &", "background"},
		{"or", "kubectl get pods || ls", "shell"},
		{"and", "kubectl get pods && ls", "shell"},
		{"pipe", "kubectl get pods | ls", "shell"},
		{"semicolon list", "kubectl get pods; ls", "shell"},
		{"newline list", "kubectl get pods\nls", "shell"},
		{"assign", "X=1 kubectl get pods", "assign"},
		{"assign only", "X=1", "assign"},
		{"eval", "eval ls", "forbidden_cmd"},
		{"source", "source x.sh", "forbidden_cmd"},
		{"dot", ". x.sh", "forbidden_cmd"},
		{"exec builtin", "exec ls", "forbidden_cmd"},
		{"env", "env FOO=1 ls", "forbidden_cmd"},
		{"sudo", "sudo ls", "forbidden_cmd"},
		{"xargs", "xargs rm", "forbidden_cmd"},
		{"stdin", "ls < in.txt", "redirect_kind"},
		{"glob", "ls *.go", "glob"},
		{"brace", "ls {a,b}", "brace"},
		{"tilde", "ls ~/x", "tilde"},
		{"heredoc", "cat <<EOF\nx\nEOF", "heredoc"},
		{"herestring", "cat <<< x", "syntax"},
		{"fd dup", "ls 2>&1", "redirect_kind"},
		{"fd number", "ls 2>x", "redirect_kind"},
		{"redirect outside", "ls > /etc/passwd", "redirect_outside"},
		{"redirect dotdot", "ls > ../x", "redirect_outside"},
		{"two redirects", "ls > a > b", "redirect_count"},
		{"syntax", "ls 'unterminated", "syntax"},
		{"negation", "! ls", "compound"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			_, err := Parse(c.src, wt)
			var r *Refusal
			if !errors.As(err, &r) {
				t.Fatalf("want refusal %s, got %v", c.code, err)
			}
			if r.Code != c.code || r.Escapable {
				t.Fatalf("code = %s escapable=%v, want %s", r.Code, r.Escapable, c.code)
			}
		})
	}
}

func TestParseAccepts(t *testing.T) {
	wt := t.TempDir()
	cases := []struct {
		name, src string
		want      [][][]string
	}{
		{"plain", "kubectl get pods", [][][]string{{{"kubectl", "get", "pods"}}}},
		{"single quote", `curl -H 'A: b c'`, [][][]string{{{"curl", "-H", "A: b c"}}}},
		{"double quote", `curl -d "{\"a\":1}"`, [][][]string{{{"curl", "-d", `{"a":1}`}}}},
		{"escaped space and glob", `ls a\ b \*`, [][][]string{{{"ls", "a b", "*"}}}},
		{"quoted glob and dollar", `ls '*' '$X'`, [][][]string{{{"ls", "*", "$X"}}}},
		{"comment", "ls # note", [][][]string{{{"ls"}}}},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			s, err := Parse(c.src, wt)
			if err != nil {
				t.Fatal(err)
			}
			var got [][][]string
			for _, st := range s.Stages {
				var p [][]string
				for _, cmd := range st {
					p = append(p, cmd.Argv)
				}
				got = append(got, p)
			}
			if !reflect.DeepEqual(got, c.want) {
				t.Fatalf("got %v want %v", got, c.want)
			}
		})
	}
}

func TestParseRedirects(t *testing.T) {
	wt := t.TempDir()
	root, _ := filepath.EvalSymlinks(wt)
	s, err := Parse("ls > out.txt", wt)
	if err != nil {
		t.Fatal(err)
	}
	if got := s.Stages[0][0].Redirects; len(got) != 1 || got[0].Path != filepath.Join(root, "out.txt") || got[0].Op != ">" {
		t.Fatalf("redirects = %+v", got)
	}
	if _, err := Parse("ls >> sub/../in.txt", wt); err != nil {
		t.Fatalf("inside redirect refused: %v", err)
	}
	outside := t.TempDir()
	if err := os.Symlink(outside, filepath.Join(wt, "link")); err != nil {
		t.Fatal(err)
	}
	for _, src := range []string{"ls > link/x", "ls > link", "ls > sub/../../x"} {
		var r *Refusal
		if _, err := Parse(src, wt); !errors.As(err, &r) || r.Code != "redirect_outside" {
			t.Fatalf("%q: want redirect_outside, got %v", src, err)
		}
	}
	// .git is the sandbox's own: the pointer file of a linked worktree, a checkout's git dir, and a link onto either.
	if err := os.MkdirAll(filepath.Join(wt, "sub"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Join(wt, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink("../.git", filepath.Join(wt, "sub", "alias")); err != nil {
		t.Fatal(err)
	}
	for _, src := range []string{"ls > .git", "ls >> .git/config", "ls > sub/../.git/hooks/pre-commit", "ls > sub/alias", "ls > sub/.GIT/x"} {
		var gr *Refusal
		if _, err := Parse(src, wt); !errors.As(err, &gr) || gr.Code != "redirect_git" || gr.Escapable {
			t.Fatalf("%q: want redirect_git, got %v", src, err)
		}
	}
	var r *Refusal
	if _, err := Parse("ls > out.txt", ""); !errors.As(err, &r) || r.Code != "redirect_outside" {
		t.Fatalf("no worktree: got %v", err)
	}
}
