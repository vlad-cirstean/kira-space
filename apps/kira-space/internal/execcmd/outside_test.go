package execcmd

import "testing"

// OutsideProbe feeds the deny rules of a raw command: a wrong read must fail closed, never name another target.
func TestOutsideProbe(t *testing.T) {
	cases := []struct {
		name, verb, target string
		argv               []string
		known              bool
	}{
		{"separate value", "delete", "prod-1", []string{"kubectl", "delete", "pod", "web", "--context", "prod-1", "--cascade=orphan"}, true},
		{"attached value", "delete", "prod-1", []string{"kubectl", "--context=prod-1", "delete", "pod", "web", "--cascade=orphan"}, true},
		{"docker short flag", "run", "prod", []string{"docker", "-c", "prod", "run", "alpine"}, true},
		{"gh attached short", "pr", "acme/api", []string{"gh", "pr", "merge", "-Racme/api", "--auto"}, true},
		{"no target flag", "delete", "", []string{"kubectl", "delete", "pod", "web", "--cascade=orphan"}, false},
		{"two different targets", "delete", "", []string{"kubectl", "delete", "pod", "--context", "a", "--context=b", "--cascade=orphan"}, false},
		{"target after double dash", "run", "", []string{"docker", "run", "alpine", "--", "--context", "prod"}, false},
		{"curl has no target flag", "", "", []string{"curl", "--context", "x", "https://example.com"}, false},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			verb, target, known := OutsideProbe(c.argv)
			if verb != c.verb || target != c.target || known != c.known {
				t.Fatalf("OutsideProbe(%v) = %q %q %v, want %q %q %v", c.argv, verb, target, known, c.verb, c.target, c.known)
			}
		})
	}
}
