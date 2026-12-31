// Package fakehost is a second code host for flow tests, speaking "merge requests" on forge.test.
// It lives in the test process; a test backend asks it over the test.codeHost host calls.
package fakehost

import (
	"context"
	"fmt"
	"net/url"
	"regexp"
	"slices"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

const ID = "forge"

const Host = "forge.test"

// Status is a host call's actionability.
type Status = testseam.HostStatus

// Provider is what answers one code host's calls: githost.Provider and the optional interfaces a
// forge has, over the wire types. A test wraps a Forge to change one answer.
type Provider interface {
	ID() string
	Terms() githost.Terms
	ParseRemote(remoteURL string) (githost.Repo, bool)
	Claims(ctx context.Context, host string) bool
	Status(ctx context.Context, r githost.Repo) Status
	Account(ctx context.Context, r githost.Repo) string
	ForCommit(ctx context.Context, r githost.Repo, sha string) ([]githost.ChangeRequest, Status)
	ForBranch(ctx context.Context, r githost.Repo, branch string) ([]githost.ChangeRequest, Status)
	Open(ctx context.Context, r githost.Repo) ([]githost.ChangeRequest, Status)
	ChangeRequestURL(r githost.Repo, number int) string
	RepoURL(r githost.Repo) string
	BranchURL(r githost.Repo, branch string) string
	IsChangeRequestURL(ctx context.Context, u *url.URL) bool
	ParseLink(raw string) (githost.Link, bool)
	Page(ctx context.Context, r githost.Repo, cursor string, first int) (githost.ChangeRequestPage, Status)
	Probe(ctx context.Context, r githost.Repo, etag string) (bool, string, Status)
	Checks(ctx context.Context, r githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, Status)
	ReviewTarget(ctx context.Context, r githost.Repo, number int) (githost.ReviewTarget, Status)
	SubmitReview(ctx context.Context, r githost.Repo, number int, rv githost.Review) Status
	Comment(ctx context.Context, r githost.Repo, number int, body string) Status
	ParseChangeRequestLink(ctx context.Context, raw string) (githost.Repo, int, bool)
	CommentOnLines(ctx context.Context, r githost.Repo, number int, c githost.LineComment) Status
	Setup() clisetup.Setup
	CLIStatus(ctx context.Context, refresh bool) Status
}

// Forge is a Provider over in-memory data; every call is recorded.
type Forge struct {
	mu       sync.Mutex
	crs      []githost.ChangeRequest
	calls    []string
	rev      int
	account  string
	limited  time.Time
	offline  bool
	hold     chan struct{}
	authors  map[int]string
	reviews  map[int][]githost.Review
	comments map[int][]string
	lines    map[int][]githost.LineComment
}

var _ Provider = (*Forge)(nil)

// New returns an empty fake host.
func New() *Forge {
	return &Forge{
		account: "forger", authors: map[int]string{}, reviews: map[int][]githost.Review{}, comments: map[int][]string{},

		lines: map[int][]githost.LineComment{},
	}
}

func (f *Forge) AddChangeRequest(cr githost.ChangeRequest) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.crs = append(f.crs, cr)
	f.rev++
}

func (f *Forge) SetChangeRequest(cr githost.ChangeRequest) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.rev++
	for i := range f.crs {
		if f.crs[i].Number == cr.Number {
			f.crs[i] = cr
			return
		}
	}
	f.crs = append(f.crs, cr)
}

func (f *Forge) RemoveChangeRequest(number int) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.rev++
	f.crs = slices.DeleteFunc(f.crs, func(cr githost.ChangeRequest) bool { return cr.Number == number })
}

// SetChecksState sets a merge request's CI state without changing the host's listing.
func (f *Forge) SetChecksState(number int, state string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for i := range f.crs {
		if f.crs[i].Number == number {
			f.crs[i].ChecksState = state
		}
	}
}

func (f *Forge) touch(number int) {
	f.rev++
	for i := range f.crs {
		if f.crs[i].Number == number {
			f.crs[i].UpdatedAt = max(f.crs[i].UpdatedAt+1, time.Now().UnixMilli())
		}
	}
}

// SetAccount changes the signed-in account name.
func (f *Forge) SetAccount(name string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.account = name
}

func (f *Forge) SetRateLimited(until time.Time) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.limited = until
}

func (f *Forge) SetHead(number int, sha string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for i := range f.crs {
		if f.crs[i].Number == number {
			f.crs[i].HeadSha = sha
			f.rev++
		}
	}
}

func (f *Forge) Calls() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return slices.Clone(f.calls)
}

// ResetCalls forgets every recorded call.
func (f *Forge) ResetCalls() {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.calls = nil
}

func (f *Forge) Count(prefix string) int {
	n := 0
	for _, c := range f.Calls() {
		if strings.HasPrefix(c, prefix) {
			n++
		}
	}
	return n
}

func (f *Forge) record(call string) {
	f.mu.Lock()
	f.calls = append(f.calls, call)
	f.mu.Unlock()
}

func (f *Forge) ID() string { return ID }

func (f *Forge) Terms() githost.Terms {
	return githost.Terms{
		Label: "Forge", ChangeRequest: "Merge request", ChangeRequestNoun: "merge request",
		ChangeRequestShort: "MR", CLI: "Forge CLI",
	}
}

var remotePattern = regexp.MustCompile(`^(?:https://|git@)forge\.test[/:]([^/\s]+)/([^/\s]+?)(?:\.git)?/?$`)

func (f *Forge) ParseRemote(remoteURL string) (githost.Repo, bool) {
	m := remotePattern.FindStringSubmatch(strings.TrimSpace(remoteURL))
	if m == nil {
		return githost.Repo{}, false
	}
	return githost.Repo{Host: Host, Owner: m[1], Name: m[2]}, true
}

func (f *Forge) Claims(_ context.Context, host string) bool { return host == Host }

func (f *Forge) Status(context.Context, githost.Repo) Status {
	return Status{Kind: githost.KindOK, Host: Host, Account: f.accountName()}
}

func (f *Forge) Account(context.Context, githost.Repo) string { return f.accountName() }

func (f *Forge) accountName() string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.account
}

// Hold makes ForCommit, ForBranch and Open wait until release runs or the context ends.
func (f *Forge) Hold() (release func()) {
	f.mu.Lock()
	defer f.mu.Unlock()
	gate := make(chan struct{})
	f.hold = gate
	var once sync.Once
	return func() {
		once.Do(func() {
			f.mu.Lock()
			if f.hold == gate {
				f.hold = nil
			}
			f.mu.Unlock()
			close(gate)
		})
	}
}

func (f *Forge) held(ctx context.Context) bool {
	f.mu.Lock()
	gate := f.hold
	f.mu.Unlock()
	if gate == nil {
		return true
	}
	select {
	case <-gate:
		return true
	case <-ctx.Done():
		return false
	}
}

var errHeldCancelled = Status{Kind: githost.KindForbidden, Host: Host, Reason: "cancelled while held"}

func (f *Forge) ForCommit(ctx context.Context, _ githost.Repo, sha string) ([]githost.ChangeRequest, Status) {
	f.record("ForCommit:" + sha)
	if !f.held(ctx) {
		return nil, errHeldCancelled
	}
	return f.match(func(cr githost.ChangeRequest) bool { return cr.HeadSha == sha })
}

func (f *Forge) ForBranch(ctx context.Context, _ githost.Repo, branch string) ([]githost.ChangeRequest, Status) {
	f.record("ForBranch:" + branch)
	if !f.held(ctx) {
		return nil, errHeldCancelled
	}
	return f.match(func(cr githost.ChangeRequest) bool { return cr.HeadRef == branch })
}

func (f *Forge) Open(ctx context.Context, _ githost.Repo) ([]githost.ChangeRequest, Status) {
	f.record("Open")
	if !f.held(ctx) {
		return nil, errHeldCancelled
	}
	return f.match(func(cr githost.ChangeRequest) bool { return cr.State == "open" || cr.State == "draft" })
}

func (f *Forge) SetOffline(v bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.offline = v
}

func (f *Forge) match(keep func(githost.ChangeRequest) bool) ([]githost.ChangeRequest, Status) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.offline {
		return nil, Status{Kind: githost.KindUnauthenticated, Host: Host, Reason: "offline"}
	}
	var out []githost.ChangeRequest
	for _, cr := range f.crs {
		if keep(cr) {
			out = append(out, cr)
		}
	}
	return out, Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) ChangeRequestURL(r githost.Repo, number int) string {
	return fmt.Sprintf("%s/-/merge_requests/%d", f.RepoURL(r), number)
}

func (f *Forge) RepoURL(r githost.Repo) string {
	return fmt.Sprintf("https://%s/%s/%s", r.Host, r.Owner, r.Name)
}

func (f *Forge) BranchURL(r githost.Repo, branch string) string {
	parts := strings.Split(branch, "/")
	for i, p := range parts {
		parts[i] = url.PathEscape(p)
	}
	return f.RepoURL(r) + "/-/tree/" + strings.Join(parts, "/")
}

var mergeRequestPath = regexp.MustCompile(`^/[\w.-]+/[\w.-]+/-/merge_requests/[0-9]+$`)

func (f *Forge) IsChangeRequestURL(_ context.Context, u *url.URL) bool {
	return u.Scheme == "https" && u.Host == Host && mergeRequestPath.MatchString(u.Path)
}

var linkPattern = regexp.MustCompile(`^https://forge\.test/[^/\s]+/([^/\s]+)/-/(issues|merge_requests)/(\d+)`)

func (f *Forge) ParseLink(raw string) (githost.Link, bool) {
	m := linkPattern.FindStringSubmatch(strings.TrimSpace(raw))
	if m == nil {
		return githost.Link{}, false
	}
	if m[2] == "merge_requests" {
		return githost.Link{Provider: ID, Kind: githost.LinkChangeRequest, Ref: m[1] + "!" + m[3]}, true
	}
	return githost.Link{Provider: ID, Kind: githost.LinkIssue, Ref: m[1] + "#" + m[3]}, true
}

func (f *Forge) rateLimit() (Status, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.limited.IsZero() || !time.Now().Before(f.limited) {
		return Status{}, false
	}
	return Status{Kind: githost.KindForbidden, Host: Host, Reason: "rate limit exhausted", RateLimited: true, ResetAtMs: f.limited.UnixMilli()}, true
}

func nodeID(number int) string { return fmt.Sprintf("MR_%d", number) }

func (f *Forge) withSyncFields(cr githost.ChangeRequest) githost.ChangeRequest {
	cr.NodeID = nodeID(cr.Number)
	cr.Draft = cr.State == "draft"
	return cr
}

func (f *Forge) Page(_ context.Context, _ githost.Repo, cursor string, first int) (githost.ChangeRequestPage, Status) {
	f.record("Page:" + cursor)
	if st, limited := f.rateLimit(); limited {
		return githost.ChangeRequestPage{}, st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	sorted := slices.Clone(f.crs)
	sort.SliceStable(sorted, func(i, j int) bool {
		if sorted[i].UpdatedAt != sorted[j].UpdatedAt {
			return sorted[i].UpdatedAt > sorted[j].UpdatedAt
		}
		return sorted[i].Number > sorted[j].Number
	})
	start, _ := strconv.Atoi(cursor)
	start = min(max(start, 0), len(sorted))
	end := min(start+max(first, 1), len(sorted))
	page := githost.ChangeRequestPage{EndCursor: strconv.Itoa(end), HasNext: end < len(sorted)}
	for _, cr := range sorted[start:end] {
		page.Items = append(page.Items, f.withSyncFields(cr))
	}
	return page, Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) Probe(_ context.Context, _ githost.Repo, etag string) (bool, string, Status) {
	if st, limited := f.rateLimit(); limited {
		f.record("Probe:limited")
		return false, "", st
	}
	f.mu.Lock()
	current := "r" + strconv.Itoa(f.rev)
	f.mu.Unlock()
	if etag == current {
		f.record("Probe:304")
		return false, current, Status{Kind: githost.KindOK, Host: Host}
	}
	f.record("Probe:200")
	return true, current, Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) Checks(_ context.Context, _ githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, Status) {
	f.record("Checks:" + strconv.Itoa(len(nodeIDs)))
	if st, limited := f.rateLimit(); limited {
		return nil, st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	var out []githost.ChangeRequest
	for _, cr := range f.crs {
		if slices.Contains(nodeIDs, nodeID(cr.Number)) {
			out = append(out, f.withSyncFields(cr))
		}
	}
	return out, Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) SetAuthor(number int, login string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.authors[number] = login
}

func (f *Forge) Reviews(number int) []githost.Review {
	f.mu.Lock()
	defer f.mu.Unlock()
	return slices.Clone(f.reviews[number])
}

func (f *Forge) Comments(number int) []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return slices.Clone(f.comments[number])
}

func (f *Forge) LineComments(number int) []githost.LineComment {
	f.mu.Lock()
	defer f.mu.Unlock()
	return slices.Clone(f.lines[number])
}

// CommentOnLines records a line comment.
func (f *Forge) CommentOnLines(_ context.Context, _ githost.Repo, number int, c githost.LineComment) Status {
	f.record("CommentOnLines:" + strconv.Itoa(number))
	if st, limited := f.rateLimit(); limited {
		return st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if _, ok := f.find(number); !ok {
		return f.goneStatus()
	}
	f.lines[number] = append(f.lines[number], c)
	return Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) goneStatus() Status {
	return Status{Kind: githost.KindForbidden, Host: Host, Reason: "not found", Gone: true}
}

// find returns merge request number, under f.mu.
func (f *Forge) find(number int) (githost.ChangeRequest, bool) {
	for _, cr := range f.crs {
		if cr.Number == number {
			return cr, true
		}
	}
	return githost.ChangeRequest{}, false
}

func (f *Forge) ReviewTarget(_ context.Context, _ githost.Repo, number int) (githost.ReviewTarget, Status) {
	f.record("ReviewTarget:" + strconv.Itoa(number))
	if st, limited := f.rateLimit(); limited {
		return githost.ReviewTarget{}, st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	cr, ok := f.find(number)
	if !ok {
		return githost.ReviewTarget{}, f.goneStatus()
	}
	return githost.ReviewTarget{Title: cr.Title, State: cr.State, HeadSha: cr.HeadSha, Author: f.authors[number]},
		Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) SubmitReview(_ context.Context, _ githost.Repo, number int, rv githost.Review) Status {
	f.record("SubmitReview:" + strconv.Itoa(number))
	if st, limited := f.rateLimit(); limited {
		return st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if _, ok := f.find(number); !ok {
		return f.goneStatus()
	}
	if rv.Event != githost.ReviewComment && strings.EqualFold(f.authors[number], f.account) {
		return Status{Kind: githost.KindForbidden, Host: Host, Reason: "you cannot approve your own merge request"}
	}
	f.reviews[number] = append(f.reviews[number], rv)
	return Status{Kind: githost.KindOK, Host: Host}
}

func (f *Forge) Comment(_ context.Context, _ githost.Repo, number int, body string) Status {
	f.record("Comment:" + strconv.Itoa(number))
	if st, limited := f.rateLimit(); limited {
		return st
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if _, ok := f.find(number); !ok {
		return f.goneStatus()
	}
	f.comments[number] = append(f.comments[number], body)
	f.touch(number)
	return Status{Kind: githost.KindOK, Host: Host}
}

var detailLinkPattern = regexp.MustCompile(`^https://forge\.test/([\w.-]+)/([\w.-]+)/-/merge_requests/(\d+)/?(?:[?#].*)?$`)

// ParseChangeRequestLink reads a merge request link; issue links miss.
func (f *Forge) ParseChangeRequestLink(_ context.Context, raw string) (githost.Repo, int, bool) {
	m := detailLinkPattern.FindStringSubmatch(strings.TrimSpace(raw))
	if m == nil {
		return githost.Repo{}, 0, false
	}
	n, err := strconv.Atoi(m[3])
	if err != nil || n <= 0 {
		return githost.Repo{}, 0, false
	}
	return githost.Repo{Host: Host, Owner: m[1], Name: m[2]}, n, true
}

func (f *Forge) Setup() clisetup.Setup {
	return clisetup.Setup{
		DocsURL: "https://forge.test/cli",
		Steps: []clisetup.Step{
			{Purpose: clisetup.PurposeInstall, Command: "brew install forge"},
			{Purpose: clisetup.PurposeLogin, Command: "forge login"},
			{Purpose: clisetup.PurposeCheck, Command: "forge status"},
		},
	}
}

func (f *Forge) CLIStatus(ctx context.Context, _ bool) Status {
	return f.Status(ctx, githost.Repo{Host: Host})
}
