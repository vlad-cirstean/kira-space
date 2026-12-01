package execcmd

import (
	"context"
	"strings"
	"testing"
)

func TestSelectRestrictions(t *testing.T) {
	cases := []struct {
		name, expr, wantCompile, wantRun string
	}{
		{"env", "env", "", ""},
		{"$ENV", "$ENV", "", ""},
		{"input", "input", "not allowed", ""},
		{"inputs", "[inputs]", "not allowed", ""},
		{"debug", "debug", "not defined", ""},
		{"stderr", "stderr", "not defined", ""},
		{"input_filename", "input_filename", "not defined", ""},
		{"halt", "halt", "", "halt"},
		{"halt_error", "halt_error", "", "halt"},
		{"import", `import "a" as a; .`, "cannot load", ""},
		{"include", `include "a"; .`, "cannot load", ""},
		{"timeout", "[range(1e9)]", "", "ran over"},
		{"output cap", `[range(100000)] | .[] | tostring`, "", "narrow the filter"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			code, err := CompileSelect(c.expr)
			if c.wantCompile != "" {
				if err == nil || !strings.Contains(err.Error(), c.wantCompile) {
					t.Fatalf("compile = %v, want %q", err, c.wantCompile)
				}
				return
			}
			if err != nil {
				t.Fatalf("compile: %v", err)
			}
			out, err := RunSelect(context.Background(), code, map[string]any{})
			if c.wantRun != "" {
				if err == nil || !strings.Contains(err.Error(), c.wantRun) {
					t.Fatalf("run = %v, %v, want %q", out, err, c.wantRun)
				}
				return
			}
			if err != nil {
				t.Fatalf("run: %v", err)
			}
			if m, ok := out.(map[string]any); !ok || len(m) != 0 {
				t.Fatalf("%s leaked %v, want an empty object", c.expr, out)
			}
		})
	}
}

func TestTailLinesKeepsWholeLines(t *testing.T) {
	got, cut := TailLines("one\ntwo\nthree\n", 10)
	if !cut || got != "two\nthree\n" {
		t.Fatalf("TailLines = %q, %v, want the last whole lines", got, cut)
	}
	if got, cut := TailLines("one\ntwo\n", 8); cut || got != "one\ntwo\n" {
		t.Fatalf("TailLines at the cap = %q, %v, want it whole", got, cut)
	}
	if got, cut := TailLines("one\ntwo\nthree\n", 9); !cut || got != "three\n" {
		t.Fatalf("TailLines mid line = %q, %v", got, cut)
	}
}
