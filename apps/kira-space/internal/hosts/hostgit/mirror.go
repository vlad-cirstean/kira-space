package hostgit

import (
	"context"
	"fmt"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Mirrors is the desktop's bare repositories for one host, one per repository id, under Dir
// (<KiraSpaceHome>/hosts/<id>/mirrors). A mirror holds what the host's repo holds and what the
// base branch had at the last seed or pull; the desktop pushes to origin from it.
type Mirrors struct {
	Dir string
	Git Git
}

// Path is the mirror directory of repoID.
func (m *Mirrors) Path(repoID string) (string, error) {
	if err := checkID("repo", repoID); err != nil {
		return "", err
	}
	return filepath.Join(m.Dir, repoID+".git"), nil
}

// Existing is the mirror directory of repoID, which must have been seeded already: a routed op
// never creates one, so a host cannot name a repository it was never given.
func (m *Mirrors) Existing(repoID string) (string, error) {
	p, err := m.Path(repoID)
	if err != nil {
		return "", err
	}
	if _, err := fileservice.Host().Stat(filepath.Join(p, "HEAD")); err != nil {
		return "", fmt.Errorf("hostgit: repo %q is not seeded on this host", repoID)
	}
	return p, nil
}

// Ensure creates the bare mirror when it does not exist yet.
func (m *Mirrors) Ensure(ctx context.Context, repoID string) (string, error) {
	p, err := m.Path(repoID)
	if err != nil {
		return "", err
	}
	if _, err := fileservice.Host().Stat(filepath.Join(p, "HEAD")); err == nil {
		return p, nil
	}
	if err := fileservice.HostPrivate().MkdirAll(m.Dir); err != nil {
		return "", err
	}
	if _, err := m.Git.Run(ctx, m.Dir, nil, "init", "--bare", "-q", p); err != nil {
		return "", err
	}
	return p, nil
}

// CheckBranch refuses a name git would not take as a branch, so it never reaches a refspec or a
// path unchecked.
func (m *Mirrors) CheckBranch(ctx context.Context, name string) error {
	if strings.HasPrefix(name, "-") {
		return fmt.Errorf("hostgit: bad branch %q", name)
	}
	if _, err := m.Git.Run(ctx, m.Dir, nil, "check-ref-format", "--branch", name); err != nil {
		return fmt.Errorf("hostgit: bad branch %q", name)
	}
	return nil
}

// Update makes the mirror's branch equal to branch in source, a repository on this machine (the
// user's own clone). Local objects only: no network, no credential.
func (m *Mirrors) Update(ctx context.Context, repoID, source, branch string) error {
	p, err := m.Ensure(ctx, repoID)
	if err != nil {
		return err
	}
	if err := m.CheckBranch(ctx, branch); err != nil {
		return err
	}
	_, err = m.Git.Run(ctx, p, nil, "fetch", "-q", "--no-tags", source, "+refs/heads/"+branch+":refs/heads/"+branch)
	return err
}

// ServePeer answers the reverse pack streams a host's runner opens (the host fetching from its
// mirror). It is client.Options.OnPeerStream for a Conn to this host. Streams it does not know are
// closed with no reply.
func (m *Mirrors) ServePeer(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	ps, ok := first.(*proto.PackStream)
	if !ok {
		return
	}
	p, err := m.Path(ps.Repo)
	if err == nil {
		if _, serr := fileservice.Host().Stat(filepath.Join(p, "HEAD")); serr != nil {
			err = fmt.Errorf("hostgit: no mirror for repo %q", ps.Repo)
		}
	}
	if err != nil {
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeNoSession, Message: err.Error()})
		return
	}
	_ = client.ServePack(ctx, ps, st, p)
}

// FetchHost fetches refspecs from a repository in the host (hostRepo, an absolute host path) into
// the mirror of repoID over a pack stream: only objects the mirror lacks cross the link. b carries
// the stream through the running app; kira is the executable that answers `gitbridge`.
func (m *Mirrors) FetchHost(ctx context.Context, b *Bridge, kira, hostID, repoID, hostRepo string, refspecs ...string) error {
	p, err := m.Ensure(ctx, repoID)
	if err != nil {
		return err
	}
	url, err := b.URL(kira, hostID, hostRepo)
	if err != nil {
		return err
	}
	args := append([]string{"-c", "protocol.ext.allow=always", "fetch", "-q", "--no-tags", url}, refspecs...)
	_, err = m.Git.Run(ctx, p, b.Env(), args...)
	return err
}
