package bridge

import (
	"context"
	"errors"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// HostRecords is the stored hosts. *hosts.Store satisfies it.
type HostRecords interface {
	Create(hosts.Host) (hosts.Host, error)
	Update(hosts.Host) (hosts.Host, error)
	Get(id string) (hosts.Host, error)
	List() ([]hosts.Host, error)
	Delete(id string) error
	TaskCount(id string) (int, error)
}

// HostRuntime runs the hosts: container, image and runner link. *hosts.Manager satisfies it.
type HostRuntime interface {
	Info(id string) hosts.Info
	BuildLog(id string) string
	Build(ctx context.Context, id string) (hosts.Info, error)
	Start(ctx context.Context, id string) (hosts.Info, error)
	Stop(ctx context.Context, id string) (hosts.Info, error)
	Recreate(ctx context.Context, id string) (hosts.Info, error)
	Remove(ctx context.Context, id string) error
}

// HostOpLog is the routed git ops a host sent to this desktop. *repos.HostGitOpsRepo satisfies it.
type HostOpLog interface {
	ListByHost(hostID string, limit int) ([]repos.HostGitOp, error)
}

// HostsService lists, edits and runs the Docker hosts. Runtime is nil when this build has no
// engine: records still edit, and running one answers noEngine.
type HostsService struct {
	Records HostRecords
	Runtime HostRuntime
	OpLog   HostOpLog
	Emit    appcore.Emitter
	// StopWork ends the work running in a host before its container stops, so each task shows a
	// stop by the user and not a lost runner. Nil skips it.
	StopWork func(ctx context.Context, hostID string) error
	// Remote reports whether the Docker daemon behind the hosts is remote (tcp or ssh endpoint) and
	// not a local socket or pipe. Nil reads as local.
	Remote func() bool
	// Removed drops the desktop's own state for a host that was removed (mirrors, task caches).
	Removed func(hostID string) error
}

// HostView is one host with its live state; ChannelHostsChanged carries the whole list.
type HostView struct {
	ID              string          `json:"id"`
	Name            string          `json:"name"`
	Kind            string          `json:"kind"`
	Image           hosts.ImageSpec `json:"image"`
	SeedDepth       *int            `json:"seedDepth"`
	State           string          `json:"state"`
	Reason          string          `json:"reason"`
	RunnerVersion   string          `json:"runnerVersion"`
	RecreatePending bool            `json:"recreatePending"`
	// Remote: the Docker daemon is reached over tcp or ssh. Derived at read time.
	Remote bool `json:"remote"`
}

// HostOpView is one routed git op of a host. Replayed ops waited in the host's queue while the
// desktop was away; a blocked one carries git's message in Reason.
type HostOpView struct {
	OpID      uint   `json:"opId"`
	Op        string `json:"op"`
	RepoID    string `json:"repoId"`
	Branch    string `json:"branch"`
	State     string `json:"state"`
	Reason    string `json:"reason"`
	Replayed  bool   `json:"replayed"`
	CreatedMs int64  `json:"createdMs"`
	DoneMs    int64  `json:"doneMs"`
}

// hostOpsLimit is how many of a host's newest ops Ops returns.
const hostOpsLimit = 100

// HostFieldsArgs are the fields a user edits.
type HostFieldsArgs struct {
	Name      string          `json:"name"`
	Image     hosts.ImageSpec `json:"image"`
	SeedDepth *int            `json:"seedDepth"`
}

// UpdateHostArgs edits host ID.
type UpdateHostArgs struct {
	ID string `json:"id"`
	HostFieldsArgs
}

// HostIDArgs names one host.
type HostIDArgs struct {
	ID string `json:"id"`
}

func (s *HostsService) remote() bool { return s.Remote != nil && s.Remote() }

func (s *HostsService) view(h hosts.Host) HostView { return s.viewIn(h, s.remote()) }

func (s *HostsService) viewIn(h hosts.Host, remote bool) HostView {
	v := HostView{Remote: remote, ID: h.ID, Name: h.Name, Kind: h.Kind, Image: h.Image, SeedDepth: h.SeedDepth, State: string(hosts.StateAbsent)}
	if s.Runtime != nil {
		info := s.Runtime.Info(h.ID)
		v.State, v.Reason, v.RunnerVersion, v.RecreatePending = string(info.State), info.Reason, info.RunnerVersion, info.RecreatePending
	}
	return v
}

func (s *HostsService) views() ([]HostView, error) {
	list, err := s.Records.List()
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	out := make([]HostView, 0, len(list))
	remote := s.remote()
	for _, h := range list {
		out = append(out, s.viewIn(h, remote))
	}
	return out, nil
}

// PublishHosts pushes the whole list to every window; the manager calls it on each state change.
// Unbound: a method would reach the renderer.
func PublishHosts(s *HostsService) {
	if list, err := s.views(); err == nil {
		s.Emit.Emit(ChannelHostsChanged, list)
	}
}

// List is every host ordered by name.
func (s *HostsService) List() ([]HostView, error) { return s.views() }

func hostsErr(err error) error {
	keys := []struct {
		is  error
		key string
	}{
		{hosts.ErrName, "backend.space.hosts.name.body"},
		{hosts.ErrKind, "backend.space.hosts.kind.body"},
		{hosts.ErrImageKind, "backend.space.hosts.imageKind.body"},
		{hosts.ErrBaseMissing, "backend.space.hosts.baseMissing.body"},
		{hosts.ErrBaseSet, "backend.space.hosts.baseSet.body"},
		{hosts.ErrScriptSize, "backend.space.hosts.scriptSize.body"},
		{hosts.ErrSeedDepth, "backend.space.hosts.seedDepth.body"},
		{hosts.ErrNameTaken, "backend.space.hosts.nameTaken.body"},
		{hosts.ErrInUse, "backend.space.hosts.inUse.body"},
		{hosts.ErrSessionsLive, "backend.space.hosts.sessionsLive.body"},
		{hosts.ErrRunnerSilent, "backend.space.hosts.runnerSilent.body"},
		{hosts.ErrEngineDown, "backend.space.hosts.engineDown.body"},
	}
	for _, k := range keys {
		if errors.Is(err, k.is) {
			return ipcerr.T(ipcerr.CodeBadRequest, k.key, nil)
		}
	}
	if errors.Is(err, hosts.ErrNotFound) {
		return ipcerr.T(ipcerr.CodeNotFound, "backend.space.hosts.notFound.body", nil)
	}
	return ipcerr.InternalErr(err)
}

func (s *HostsService) fields(a HostFieldsArgs) hosts.Host {
	return hosts.Host{Name: a.Name, Kind: hosts.KindDocker, Image: a.Image, SeedDepth: a.SeedDepth}
}

// Add stores a host; nothing is built or started.
func (s *HostsService) Add(args HostFieldsArgs) (HostView, error) {
	h, err := s.Records.Create(s.fields(args))
	if err != nil {
		return HostView{}, hostsErr(err)
	}
	PublishHosts(s)
	return s.view(h), nil
}

// Update replaces name, image and seed depth. A changed image takes a Build.
func (s *HostsService) Update(args UpdateHostArgs) (HostView, error) {
	h := s.fields(args.HostFieldsArgs)
	h.ID = args.ID
	h, err := s.Records.Update(h)
	if err != nil {
		return HostView{}, hostsErr(err)
	}
	PublishHosts(s)
	return s.view(h), nil
}

// Remove deletes the host with its container and volumes. A host with tasks or live sessions
// refuses it.
func (s *HostsService) Remove(ctx context.Context, args HostIDArgs) error {
	if _, err := s.Records.Get(args.ID); err != nil {
		return hostsErr(err)
	}
	if n, err := s.Records.TaskCount(args.ID); err != nil {
		return ipcerr.InternalErr(err)
	} else if n > 0 {
		return hostsErr(hosts.ErrInUse)
	}
	if s.Runtime != nil {
		if err := s.Runtime.Remove(ctx, args.ID); err != nil {
			return hostsErr(err)
		}
	}
	if err := s.Records.Delete(args.ID); err != nil {
		return hostsErr(err)
	}
	if s.Removed != nil {
		if err := s.Removed(args.ID); err != nil {
			slog.Warn("hosts: drop state of removed host", "scope", "hosts", "host", args.ID, "err", err)
		}
	}
	PublishHosts(s)
	return nil
}

// run applies one runtime transition and returns the host's new view.
func (s *HostsService) run(ctx context.Context, id string, op func(HostRuntime, context.Context, string) (hosts.Info, error)) (HostView, error) {
	h, err := s.Records.Get(id)
	if err != nil {
		return HostView{}, hostsErr(err)
	}
	if s.Runtime == nil {
		return HostView{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.hosts.noEngine.body", nil)
	}
	_, err = op(s.Runtime, ctx, id)
	PublishHosts(s)
	if err != nil {
		return HostView{}, hostsErr(err)
	}
	return s.view(h), nil
}

// Build makes the host's image; a running container reports recreatePending.
func (s *HostsService) Build(ctx context.Context, args HostIDArgs) (HostView, error) {
	return s.run(ctx, args.ID, HostRuntime.Build)
}

// Start runs the container and connects the runner, building the image first when needed.
func (s *HostsService) Start(ctx context.Context, args HostIDArgs) (HostView, error) {
	return s.run(ctx, args.ID, HostRuntime.Start)
}

// Stop stops the container; agents in it end with it, each as a stop by the user. A host whose
// runner cannot be reached still stops: its runs then settle as lost.
func (s *HostsService) Stop(ctx context.Context, args HostIDArgs) (HostView, error) {
	if s.StopWork != nil && s.Runtime != nil {
		if _, err := s.Records.Get(args.ID); err == nil {
			if err := s.StopWork(ctx, args.ID); err != nil {
				slog.Warn("hosts: end work before stop", "scope", "hosts", "host", args.ID, "err", err)
			}
		}
	}
	return s.run(ctx, args.ID, HostRuntime.Stop)
}

// Recreate replaces the container with one from the last built image; volumes stay.
func (s *HostsService) Recreate(ctx context.Context, args HostIDArgs) (HostView, error) {
	return s.run(ctx, args.ID, HostRuntime.Recreate)
}

// BuildLog is the newest part of the host's image build output.
func (s *HostsService) BuildLog(args HostIDArgs) (string, error) {
	if s.Runtime == nil {
		return "", nil
	}
	if _, err := s.Records.Get(args.ID); err != nil {
		return "", hostsErr(err)
	}
	return s.Runtime.BuildLog(args.ID), nil
}

// Ops is the newest routed git ops of a host, newest first. The rows keep their state when the
// host goes offline: a blocked op stays blocked until its next run.
func (s *HostsService) Ops(args HostIDArgs) ([]HostOpView, error) {
	if s.OpLog == nil {
		return []HostOpView{}, nil
	}
	if _, err := s.Records.Get(args.ID); err != nil {
		return nil, hostsErr(err)
	}
	rows, err := s.OpLog.ListByHost(args.ID, hostOpsLimit)
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	out := make([]HostOpView, 0, len(rows))
	for _, r := range rows {
		out = append(out, HostOpView{
			OpID: r.OpID, Op: r.Op, RepoID: r.RepoID, Branch: r.Branch, State: r.State,
			Reason: r.Reason, Replayed: r.Replayed, CreatedMs: r.CreatedMs, DoneMs: r.DoneMs,
		})
	}
	return out, nil
}
