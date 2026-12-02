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
		{"gh attached short", "pr", "github.com/acme/api", []string{"gh", "pr", "merge", "-Racme/api", "--auto"}, true},
		{"gh separate repo normalized", "pr", "github.com/acme/api", []string{"gh", "pr", "merge", "7", "-R", "acme/api", "--admin"}, true},
		{"gh full repo kept", "pr", "ghe.corp/acme/api", []string{"gh", "pr", "merge", "7", "--repo=ghe.corp/acme/api"}, true},
		{"kubectl cluster override", "delete", "", []string{"kubectl", "--context", "dev", "--cluster", "prod-1", "--user=prod-1-admin", "delete", "pod", "web"}, false},
		{"kubectl server short attached", "delete", "", []string{"kubectl", "--context", "dev", "-shttps://prod:6443", "delete", "pod", "web"}, false},
		{"kubectl kubeconfig override", "get", "", []string{"kubectl", "--kubeconfig", "/x", "--context", "dev", "get", "pod"}, false},
		{"docker host override", "ps", "", []string{"docker", "-c", "dev", "-H", "tcp://prod:2375", "ps"}, false},
		{"unknown flag may swallow the verb", "", "prod-1", []string{"kubectl", "--context", "prod-1", "--insecure-skip-tls-verify", "delete", "pod", "get"}, true},
		{"docker -c after the verb is no context", "run", "", []string{"docker", "run", "-c", "512", "alpine"}, false},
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
