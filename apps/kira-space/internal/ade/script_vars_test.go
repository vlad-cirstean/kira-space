package ade

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

// A value carrying shell syntax must reach the script as data in every quote context.
func TestScriptCommandValuesStayData(t *testing.T) {
	dir := t.TempDir()
	marker := filepath.Join(dir, "pwned")
	evil := "x $(touch " + marker + ") `touch " + marker + "` ' \" ; touch " + marker
	for name, script := range map[string]string{
		"bare":    `printf %s {task}`,
		"double":  `printf %s "{task}"`,
		"single":  `printf %s '{task}'`,
		"mixed":   `printf %s "a '{task}' b" ; printf %s 'c "{task}" d'`,
		"comment": "# don't touch\nprintf %s {task}",
	} {
		cmd, env := scriptEnvRewrite(script, runVars{Task: evil})
		c := exec.Command("sh", "-c", cmd)
		c.Env = append(os.Environ(), env...)
		out, err := c.Output()
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		if _, err := os.Stat(marker); err == nil {
			t.Fatalf("%s: value executed", name)
		}
		if len(out) == 0 {
			t.Fatalf("%s: no output", name)
		}
	}
	cmd, env := scriptEnvRewrite(`printf %s "{task}"`, runVars{Task: evil})
	c := exec.Command("sh", "-c", cmd)
	c.Env = append(os.Environ(), env...)
	out, _ := c.Output()
	if string(out) != evil {
		t.Fatalf("got %q", out)
	}
}

// An apostrophe in a comment must not flip quote state, and a heredoc body gets the value.
func TestScriptCommentAndHeredocPlaceholders(t *testing.T) {
	for name, tc := range map[string]struct{ script, want string }{
		"comment":      {"# don't touch\necho {task}", "hello\n"},
		"trailing":     {"echo {task} # it's {task}\necho {task}", "hello\nhello\n"},
		"hash in word": {"echo a#b '{task}'", "a#b hello\n"},
		"heredoc":      {"cat <<EOF\nit's {task}\nEOF\necho {task}", "it's hello\nhello\n"},
		"quoted":       {"cat <<'EOF'\nit's {task}\nEOF\necho {task}", "it's {task}\nhello\n"},
		"dash":         {"cat <<-EOF\n\t{task}\n\tEOF\necho {task}", "hello\nhello\n"},
		"shift":        {"echo $((1<<2))\necho '{task}'", "4\nhello\n"},
		"shift var":    {"n=3; echo $(( 1 << n )) $(( (1<<n) + 1 ))\necho '{task}'", "8 9\nhello\n"},
	} {
		cmd, env := scriptEnvRewrite(tc.script, runVars{Task: "hello"})
		c := exec.Command("sh", "-c", cmd)
		c.Env = append(os.Environ(), env...)
		out, err := c.Output()
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		if string(out) != tc.want {
			t.Fatalf("%s: got %q want %q", name, out, tc.want)
		}
	}
}

// Double parens are bash only, so the rewrite is checked directly: <<= opens no heredoc and the
// quote form of the later placeholder stays right.
func TestScriptArithmeticCommandIsNoHeredoc(t *testing.T) {
	got, _ := scriptEnvRewrite("(( x <<= 1 ))\necho '{task}'", runVars{Task: "hello"})
	if want := "(( x <<= 1 ))\necho ''\"${KIRA_VAR_TASK}\"''"; got != want {
		t.Fatalf("got %q want %q", got, want)
	}
}
