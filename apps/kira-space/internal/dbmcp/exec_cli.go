package dbmcp

import (
	"context"
	"fmt"
	"os"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// execPath is the PATH registered CLIs are found on.
func (s *Server) execPath() string {
	if e := s.cfg.Exec; e != nil && e.KubeEnv != nil {
		if p := e.KubeEnv().Path; p != "" {
			return p
		}
	}
	return os.Getenv("PATH")
}

// dockerContext checks a docker --context against the known contexts and returns its host.
func (r execRun) dockerContext(res execcmd.Result) (host string, msg string) {
	f := r.s.cfg.Exec.DockerContexts
	if f == nil || res.Binary != "docker" || res.Context == "" {
		return "", ""
	}
	known, err := f()
	if err != nil {
		return "", "docker contexts could not be read: " + err.Error() + ". " + execNothingRan
	}
	if known == nil {
		return "", ""
	}
	host, ok := known[res.Context]
	if !ok {
		names := make([]string, 0, len(known))
		for n := range known {
			names = append(names, n)
		}
		sort.Strings(names)
		return "", fmt.Sprintf("no docker context %q; contexts: %s. %s", res.Context, strings.Join(names, ", "), execNothingRan)
	}
	return host, ""
}

// cardServer is the host line of the approval card: the docker endpoint or the gh host.
func cardServer(res execcmd.Result, dockerHost string) string {
	if dockerHost != "" {
		return dockerHost
	}
	host, _, _ := strings.Cut(res.Repo, "/")
	return host
}

// cli runs a registered CLI that needs no cluster: docker, gh and later ones.
func (r execRun) cli(e execcmd.Entry) (*mcp.CallToolResult, any, error) {
	s := r.s
	res := r.plan.Stages[0][0]
	dockerHost, msg := r.dockerContext(res)
	if msg != "" {
		return errResult(msg)
	}
	d, err := r.decide(res)
	if err != nil {
		return errResult(err.Error())
	}
	if d.Action == execcmd.Deny {
		return errResult(execDenyText(res, r.plan.Effect, d))
	}
	path := s.execPath()
	bin, lerr := execcmd.LookPath(e.Binary, path)
	if lerr != nil {
		return errResult(fmt.Sprintf("E_%s_MISSING: %s was not found on the PATH Kira uses. %s", strings.ToUpper(e.Binary), e.Binary, execNothingRan))
	}
	if r.plan.Prompt || d.Action != execcmd.Allow {
		name := res.RuleTarget()
		if name == "" {
			name = e.Label
		}
		req := r.request(ApprovalRequest{
			ConnectionName: name, Kind: e.Binary, Statement: argvText(res.Argv),
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: cardServer(res, dockerHost), Select: r.selectExpr, Keeps: r.keepNames()},
		})
		if out := r.ask(req); out != nil {
			return out, nil, nil
		}
		// The wait can be long: a switch, context or rule changed meanwhile wins.
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
		if _, msg := r.dockerContext(res); msg != "" {
			return errResult(msg)
		}
		d, err := r.decide(res)
		if err != nil {
			return errResult(err.Error())
		}
		if d.Action == execcmd.Deny {
			return errResult(execDenyText(res, r.plan.Effect, d))
		}
	}
	if e.Timeout > 0 {
		ctx, cancel := context.WithTimeout(r.ctx, e.Timeout)
		defer cancel()
		r.ctx, r.timeout = ctx, e.Timeout
	}
	return r.spawn(s.cfg.Exec.Other, bin, e.Env(path))
}
