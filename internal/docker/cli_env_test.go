package docker

import (
	"slices"
	"testing"
)

// A child docker CLI must reach the engine Kira resolved: a context by name (keeps its TLS files),
// DOCKER_HOST by host, and never both set.
func TestEndpointCLIEnv(t *testing.T) {
	f := newFixture(t)
	f.context("colima", "unix:///colima.sock", false)
	f.current("colima")
	cases := []struct {
		name     string
		selected string
		host     string // DOCKER_HOST in the environment
		want     []string
	}{
		{"cli current context", "", "", []string{"DOCKER_CONTEXT=colima", "DOCKER_HOST="}},
		{"selected context", "colima", "", []string{"DOCKER_CONTEXT=colima", "DOCKER_HOST="}},
		{"env host wins", "", "tcp://10.0.0.1:2375", []string{"DOCKER_HOST=tcp://10.0.0.1:2375", "DOCKER_CONTEXT="}},
	}
	for _, c := range cases {
		f.env["DOCKER_HOST"] = c.host
		ep, _, err := resolveEndpoint(f.resolveEnv(), c.selected)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		if got := ep.cliEnv(); !slices.Equal(got, c.want) {
			t.Errorf("%s: cliEnv = %v, want %v", c.name, got, c.want)
		}
	}
}
