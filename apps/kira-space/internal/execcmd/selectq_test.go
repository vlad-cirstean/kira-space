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
		{"timeout", "last(range(1e9))", "", "ran over"},
		{"output cap", `[range(100000)] | .[] | tostring`, "", "narrow the filter"},
		{"big repeat", `["x" * 2000000000, "x" * 2000000000]`, "number literal", ""},
		{"repeat by value", `"x" * (2000000000 | tonumber)`, "number literal", ""},
		{"repeat update", `. as $s | "x" |= . * 2000000000`, "number literal", ""},
		{"small repeat", `"ab" * 3 | length | . - 6 | {}`, "", ""},
		// Doubling a string passes the heap limit in tens of milliseconds, far inside the 2 s timeout;
		// a slow per-element loop would race the timeout under load.
		{"memory", `reduce range(40) as $i ("xxx"; . * 2)`, "", "too much memory"},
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
