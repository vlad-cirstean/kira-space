// Package fakehost is wireapp's fake code host behind the app's own provider interfaces, for flow
// tests that run the app in process.
package fakehost

import (
	"context"
	"encoding/json"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	wirefake "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	wire "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

const (
	ID   = wirefake.ID
	Host = wirefake.Host
)

// Forge is a githost.Provider over wirefake.Forge's data; every method not below is promoted.
type Forge struct{ *wirefake.Forge }

var (
	_ githost.Provider          = (*Forge)(nil)
	_ githost.ChangeRequestSync = (*Forge)(nil)

	_ githost.ChangeRequestReviews      = (*Forge)(nil)
	_ githost.ChangeRequestLinks        = (*Forge)(nil)
	_ githost.ChangeRequestLineComments = (*Forge)(nil)
	_ githost.CLISetup                  = (*Forge)(nil)
)

// New returns an empty fake host.
func New() *Forge { return &Forge{wirefake.New()} }

// as converts a value to its twin: the app's types and their test copies have one JSON.
func as[T any](v any) T {
	var out T
	raw, err := json.Marshal(v)
	if err == nil {
		err = json.Unmarshal(raw, &out)
	}
	if err != nil {
		panic("fakehost: " + err.Error())
	}
	return out
}

func status(s wirefake.Status) githost.Status {
	out := githost.Status{
		Kind: s.Kind, Path: s.Path, Version: s.Version, Host: s.Host, Account: s.Account, Site: s.Site,
		Probed: s.Probed, Reason: s.Reason, RateLimited: s.RateLimited, Gone: s.Gone,
	}
	if s.ResetAtMs != 0 {
		out.ResetAt = time.UnixMilli(s.ResetAtMs)
	}
	return out
}

func list(items []wire.ChangeRequest, s wirefake.Status) ([]githost.ChangeRequest, githost.Status) {
	return as[[]githost.ChangeRequest](items), status(s)
}

func (f *Forge) AddChangeRequest(cr githost.ChangeRequest) {
	f.Forge.AddChangeRequest(as[wire.ChangeRequest](cr))
}

func (f *Forge) SetChangeRequest(cr githost.ChangeRequest) {
	f.Forge.SetChangeRequest(as[wire.ChangeRequest](cr))
}

func (f *Forge) Reviews(number int) []githost.Review {
	return as[[]githost.Review](f.Forge.Reviews(number))
}

func (f *Forge) LineComments(number int) []githost.LineComment {
	return as[[]githost.LineComment](f.Forge.LineComments(number))
}

func (f *Forge) Terms() githost.Terms { return as[githost.Terms](f.Forge.Terms()) }

func (f *Forge) ParseRemote(remoteURL string) (githost.Repo, bool) {
	r, ok := f.Forge.ParseRemote(remoteURL)
	return githost.Repo(r), ok
}

func (f *Forge) Status(ctx context.Context, r githost.Repo) githost.Status {
	return status(f.Forge.Status(ctx, wire.Repo(r)))
}

func (f *Forge) Account(ctx context.Context, r githost.Repo) string {
	return f.Forge.Account(ctx, wire.Repo(r))
}

func (f *Forge) ForCommit(ctx context.Context, r githost.Repo, sha string) ([]githost.ChangeRequest, githost.Status) {
	return list(f.Forge.ForCommit(ctx, wire.Repo(r), sha))
}

func (f *Forge) ForBranch(ctx context.Context, r githost.Repo, branch string) ([]githost.ChangeRequest, githost.Status) {
	return list(f.Forge.ForBranch(ctx, wire.Repo(r), branch))
}

func (f *Forge) Open(ctx context.Context, r githost.Repo) ([]githost.ChangeRequest, githost.Status) {
	return list(f.Forge.Open(ctx, wire.Repo(r)))
}

func (f *Forge) ChangeRequestURL(r githost.Repo, number int) string {
	return f.Forge.ChangeRequestURL(wire.Repo(r), number)
}

func (f *Forge) RepoURL(r githost.Repo) string { return f.Forge.RepoURL(wire.Repo(r)) }

func (f *Forge) BranchURL(r githost.Repo, branch string) string {
	return f.Forge.BranchURL(wire.Repo(r), branch)
}

func (f *Forge) ParseLink(raw string) (githost.Link, bool) {
	l, ok := f.Forge.ParseLink(raw)
	return githost.Link(l), ok
}

func (f *Forge) Page(ctx context.Context, r githost.Repo, cursor string, first int) (githost.ChangeRequestPage, githost.Status) {
	page, s := f.Forge.Page(ctx, wire.Repo(r), cursor, first)
	return as[githost.ChangeRequestPage](page), status(s)
}

func (f *Forge) Probe(ctx context.Context, r githost.Repo, etag string) (bool, string, githost.Status) {
	changed, next, s := f.Forge.Probe(ctx, wire.Repo(r), etag)
	return changed, next, status(s)
}

func (f *Forge) Checks(ctx context.Context, r githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, githost.Status) {
	return list(f.Forge.Checks(ctx, wire.Repo(r), nodeIDs))
}

func (f *Forge) ReviewTarget(ctx context.Context, r githost.Repo, number int) (githost.ReviewTarget, githost.Status) {
	target, s := f.Forge.ReviewTarget(ctx, wire.Repo(r), number)
	return githost.ReviewTarget(target), status(s)
}

func (f *Forge) SubmitReview(ctx context.Context, r githost.Repo, number int, rv githost.Review) githost.Status {
	return status(f.Forge.SubmitReview(ctx, wire.Repo(r), number, wire.Review(rv)))
}

func (f *Forge) Comment(ctx context.Context, r githost.Repo, number int, body string) githost.Status {
	return status(f.Forge.Comment(ctx, wire.Repo(r), number, body))
}

func (f *Forge) CommentOnLines(ctx context.Context, r githost.Repo, number int, c githost.LineComment) githost.Status {
	return status(f.Forge.CommentOnLines(ctx, wire.Repo(r), number, wire.LineComment(c)))
}

func (f *Forge) ParseChangeRequestLink(ctx context.Context, raw string) (githost.Repo, int, bool) {
	r, n, ok := f.Forge.ParseChangeRequestLink(ctx, raw)
	return githost.Repo(r), n, ok
}

func (f *Forge) Setup() clisetup.Setup { return as[clisetup.Setup](f.Forge.Setup()) }

func (f *Forge) CLIStatus(ctx context.Context, refresh bool) githost.Status {
	return status(f.Forge.CLIStatus(ctx, refresh))
}
