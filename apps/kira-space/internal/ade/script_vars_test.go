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
		"bare":   `printf %s {task}`,
		"double": `printf %s "{task}"`,
		"single": `printf %s '{task}'`,
		"mixed":  `printf %s "a '{task}' b" ; printf %s 'c "{task}" d'`,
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
