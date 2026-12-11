package github

import (
	"context"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

func TestParseBranchLink(t *testing.T) {
	p := &Provider{client: NewClient(NewDiscovery(fakeLocator{path: "/gh", found: true}, okRunner(), &fakeClock{}), okRunner())}
	p.client.discovery.Status(context.Background(), "ghes.example.com")
	repo := githost.Repo{Host: "github.com", Owner: "acme", Name: "api"}
	cases := []struct {
		name string
		raw  string
		ok   bool
		want githost.BranchLink
	}{
		{"pull", "https://github.com/acme/api/pull/12", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull files", "https://github.com/acme/api/pull/12/files", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull query fragment", "https://github.com/acme/api/pull/12/commits?x=1#a", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull trailing slash", "https://github.com/acme/api/pull/12/", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull changes", "https://github.com/acme/api/pull/12/changes", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull changes sha", "https://github.com/acme/api/pull/12/changes/abc123", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull files range", "https://github.com/acme/api/pull/12/files/abc..def", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull files trailing slash", "https://github.com/acme/api/pull/12/files/", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull commits sha", "https://github.com/acme/api/pull/12/commits/abc123", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"pull checks deeper", "https://github.com/acme/api/pull/12/checks/9", false, githost.BranchLink{}},
		{"pull unknown suffix", "https://github.com/acme/api/pull/12/foo", false, githost.BranchLink{}},
		{"tree nested", "https://github.com/acme/api/tree/feat/x/src", true, githost.BranchLink{Repo: repo, TreePath: "feat/x/src"}},
		{"tree escapes", "https://github.com/acme/api/tree/feat%2Fx", true, githost.BranchLink{Repo: repo, TreePath: "feat/x"}},
		{"tree no ref", "https://github.com/acme/api/tree/", false, githost.BranchLink{}},
		{"issue trailing slash", "https://github.com/acme/api/issues/5/", true, githost.BranchLink{Repo: repo, Number: 5, Issue: true}},
		{"tree trailing slash", "https://github.com/acme/api/tree/main/", true, githost.BranchLink{Repo: repo, TreePath: "main"}},
		{"issue", "https://github.com/acme/api/issues/5", true, githost.BranchLink{Repo: repo, Number: 5, Issue: true}},
		{"http", "http://github.com/acme/api/pull/12", false, githost.BranchLink{}},
		{"unclaimed host", "https://example.com/acme/api/pull/12", false, githost.BranchLink{}},
		{"ghes host", "https://ghes.example.com/acme/api/pull/3", true, githost.BranchLink{Repo: githost.Repo{Host: "ghes.example.com", Owner: "acme", Name: "api"}, Number: 3}},
		{"git suffix", "https://github.com/acme/api.git/pull/12", true, githost.BranchLink{Repo: repo, Number: 12}},
		{"extra owner segment", "https://github.com/a/b/c/pull/12", false, githost.BranchLink{}},
		{"zero number", "https://github.com/acme/api/pull/0", false, githost.BranchLink{}},
	}
	for _, c := range cases {
		got, ok := p.ParseBranchLink(context.Background(), c.raw)
		if ok != c.ok || got != c.want {
			t.Errorf("%s: got %+v %v, want %+v %v", c.name, got, ok, c.want, c.ok)
		}
	}
}

func TestRegistryNormalizeLink(t *testing.T) {
	reg := githost.NewRegistry(New(Options{Locator: fakeLocator{}, Runner: okRunner(), Clock: &fakeClock{}}))
	const canon = "https://github.com/acme/api/issues/7"
	cases := []struct{ name, raw, want string }{
		{"canonical", canon, canon},
		{"trim", "  " + canon + "\n", canon},
		{"angle brackets", "<" + canon + ">", canon},
		{"http", "http://github.com/acme/api/issues/7", canon},
		{"host case", "https://GitHub.com/acme/api/issues/7", canon},
		{"www", "https://www.github.com/acme/api/issues/7", canon},
		{"www no scheme", "www.github.com/acme/api/issues/7", canon},
		{"no scheme", "github.com/acme/api/issues/7", canon},
		{"no scheme mixed case", "GitHub.com/acme/api/issues/7", canon},
		{"query fragment kept", canon + "?x=1#issuecomment-1", canon + "?x=1#issuecomment-1"},
		{"short ref", "acme/api#7", canon},
		{"jira key", "PROJ-12", "PROJ-12"},
		{"branch", "feat/login", "feat/login"},
		{"words", "a b/c#1", "a b/c#1"},
		{"azure", "https://dev.azure.com/org/proj/_git/repo/pullrequest/5", "https://dev.azure.com/org/proj/_git/repo/pullrequest/5"},
		{"invalid", "https://%zz", "https://%zz"},
	}
	for _, c := range cases {
		if got := reg.NormalizeLink(c.raw); got != c.want {
			t.Errorf("%s: NormalizeLink(%q) = %q, want %q", c.name, c.raw, got, c.want)
		}
	}
}

const (
	warmWait = 5 * time.Second
	warmPoll = time.Millisecond
)

func TestParseLinkOffline(t *testing.T) {
	runner := okRunner()
	runner.byFirstArg["auth"] = Result{Stdout: []byte("github.com\n  \u2713 Logged in to github.com account octocat (keyring)\nghe.acme.test\n  \u2713 Logged in to ghe.acme.test account octocat (keyring)\n")}
	p := New(Options{Locator: fakeLocator{path: "/gh", found: true}, Runner: runner, Clock: &fakeClock{}})
	const ghes = "https://ghe.acme.test/acme/api/issues/3"
	if _, ok := p.ParseLink(ghes); ok {
		t.Fatal("enterprise host parsed before gh was asked")
	}
	// The reader never waits for gh: the first call starts a background probe, a later one claims.
	for deadline := time.Now().Add(warmWait); ; time.Sleep(warmPoll) {
		if _, ok := p.ParseBranchLink(context.Background(), ghes); ok {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("ParseBranchLink did not claim a configured host")
		}
	}
	want := githost.Link{Provider: ProviderID, Kind: githost.LinkIssue, Ref: "api#3"}
	if got, ok := p.ParseLink(ghes); !ok || got != want {
		t.Fatalf("ParseLink = %+v %v, want %+v", got, ok, want)
	}
	if _, ok := p.ParseLink("https://github.com/acme/api/tree/main"); ok {
		t.Fatal("tree link is not a Link")
	}
	if got, ok := p.ParseLink("https://github.com/acme/api/pull/9/files"); !ok || got.Kind != githost.LinkChangeRequest {
		t.Fatalf("pull tab = %+v %v", got, ok)
	}
}
