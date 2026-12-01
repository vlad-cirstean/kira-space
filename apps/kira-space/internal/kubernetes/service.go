package kubernetes

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"k8s.io/apimachinery/pkg/version"
	clientcmdapi "k8s.io/client-go/tools/clientcmd/api"
	"k8s.io/klog/v2"
)

const (
	callTimeout   = 15 * time.Second
	listTimeout   = 30 * time.Second
	statusTimeout = 5 * time.Second

	defaultListPage = 500
	defaultListMax  = 5000
)

// Service is the read-only Kubernetes surface. Methods take a context and return wire types, so
// in-app consumers call it directly; BoundService adds the window streams.
type Service struct {
	store ClusterStore
	emit  appevent.Emitter
	now   func() time.Time
	env   func() Env

	listPage, listMax int
	rec               Recorder

	mu      sync.Mutex
	clients map[string]*clusterClient
	cache   clientCache
	logs    *logRegistry

	cfgMu     sync.Mutex
	cfgKey    string
	cfgLoaded loadedConfig
}

// Option tweaks NewService.
type Option func(*Service)

// WithEnv replaces the login-shell environment probe (a flow-test seam).
func WithEnv(fn func() Env) Option { return func(s *Service) { s.env = fn } }

// Env is the kubeconfig and PATH the module resolves from; exec runs kubectl with the same.
func (s *Service) Env() Env { return s.env() }

// WithListLimits sets the page size and row cap of List (a flow-test seam).
func WithListLimits(page, max int) Option {
	return func(s *Service) { s.listPage, s.listMax = page, max }
}

// WithClock replaces the wall clock used for stored timestamps.
func WithClock(now func() time.Time) Option { return func(s *Service) { s.now = now } }

var quietKlog sync.Once

// NewService builds the service over the real kubeconfig.
func NewService(store ClusterStore, emit appevent.Emitter, opts ...Option) *Service {
	// client-go logs partial discovery failures to stderr; Status and Kinds report them instead.
	quietKlog.Do(func() {
		klog.LogToStderr(false)
		klog.SetOutput(io.Discard)
	})
	probe := &shellEnv{}
	s := &Service{
		store: store, emit: emit, now: time.Now, env: probe.get,
		listPage: defaultListPage, listMax: defaultListMax,
		clients: map[string]*clusterClient{}, logs: newLogRegistry(), rec: plainRecorder{},
	}
	for _, o := range opts {
		o(s)
	}
	return s
}

// target resolves a stored cluster id against the current kubeconfig.
func (s *Service) target(id string) (loadedConfig, string, *clientcmdapi.Context, error) {
	if id == "" {
		return loadedConfig{}, "", nil, ipcerr.Required("clusterId")
	}
	rec, ok, err := s.store.Get(id)
	if err != nil {
		return loadedConfig{}, "", nil, ipcerr.Internal(err.Error())
	}
	if !ok {
		return loadedConfig{}, "", nil, unknownCluster()
	}
	ld := s.load()
	ctx := ld.cfg.Contexts[rec.Context]
	if ctx == nil || serverOf(ld.cfg, ctx) != rec.Server {
		return loadedConfig{}, "", nil, unknownCluster()
	}
	return ld, rec.Context, ctx, nil
}

// Cluster returns one stored cluster that the current kubeconfig still has; found is false otherwise.
func (s *Service) Cluster(_ context.Context, id string) (Cluster, bool, error) {
	rec, ok, err := s.store.Get(id)
	if err != nil {
		return Cluster{}, false, ipcerr.Internal(err.Error())
	}
	if !ok {
		return Cluster{}, false, nil
	}
	ld := s.load()
	c := ld.cfg.Contexts[rec.Context]
	if c == nil || serverOf(ld.cfg, c) != rec.Server {
		return Cluster{}, false, nil
	}
	return clusterOf(ld, rec, rec.Context, c), true, nil
}

func clusterOf(ld loadedConfig, rec ClusterRecord, name string, c *clientcmdapi.Context) Cluster {
	return Cluster{
		ID: rec.ID, Context: name, Cluster: c.Cluster, Server: serverOf(ld.cfg, c), User: c.AuthInfo,
		Namespace: c.Namespace, Current: name == ld.cfg.CurrentContext, Source: c.LocationOfOrigin, Mcp: rec.Mcp,
	}
}

// load returns the merged kubeconfig, re-parsed only when a file's size or mtime changed.
func (s *Service) load() loadedConfig {
	env := s.env()
	key := configFingerprint(kubeconfigPaths(env))
	s.cfgMu.Lock()
	defer s.cfgMu.Unlock()
	if s.cfgKey != key {
		s.cfgLoaded, s.cfgKey = loadConfig(env), key
	}
	return s.cfgLoaded
}

func configFingerprint(paths []string) string {
	var b strings.Builder
	for _, p := range paths {
		b.WriteString(p)
		if fi, err := os.Stat(p); err == nil {
			fmt.Fprintf(&b, "|%d|%d", fi.Size(), fi.ModTime().UnixNano())
		} else {
			b.WriteString("|-")
		}
		b.WriteByte('\n')
	}
	return b.String() + "."
}

func serverOf(cfg *clientcmdapi.Config, ctx *clientcmdapi.Context) string {
	if c := cfg.Clusters[ctx.Cluster]; c != nil {
		return c.Server
	}
	return ""
}

// client returns the cached client set for a cluster, building it when the kubeconfig entry changed.
func (s *Service) client(id string) (*clusterClient, error) {
	ld, name, ctx, err := s.target(id)
	if err != nil {
		return nil, err
	}
	sig := signature(ld.cfg, ctx)
	s.mu.Lock()
	c := s.clients[id]
	s.mu.Unlock()
	if c != nil && c.sig == sig {
		return c, nil
	}
	v, err, _ := s.cache.sf.Do(id+"\x00"+sig, func() (any, error) {
		built, err := buildClient(ld, name, s.env().Path, sig)
		if err != nil {
			return nil, err
		}
		s.mu.Lock()
		s.clients[id] = built
		s.mu.Unlock()
		return built, nil
	})
	if err != nil {
		return nil, err
	}
	return v.(*clusterClient), nil
}

// drop forgets a cluster's client and ends its log streams.
func (s *Service) drop(id string) {
	s.mu.Lock()
	c := s.clients[id]
	delete(s.clients, id)
	s.mu.Unlock()
	if c != nil {
		c.disc.InvalidateWithContext(context.Background())
	}
	s.logs.closeCluster(id)
}

// Clusters lists the kubeconfig contexts in the user's order; clusters never placed follow, current first, then by name.
func (s *Service) Clusters(context.Context) (ClustersResult, error) {
	ld := s.load()
	res := ClustersResult{Config: ld.info, Clusters: []Cluster{}}
	orders := map[string]*int{}
	now := s.now()
	for name, c := range ld.cfg.Contexts {
		server := serverOf(ld.cfg, c)
		rec, err := s.store.Ensure(name, server, now)
		if err != nil {
			return ClustersResult{}, ipcerr.Internal(err.Error())
		}
		res.Clusters = append(res.Clusters, clusterOf(ld, rec, name, c))
		orders[rec.ID] = rec.SortOrder
	}
	sort.Slice(res.Clusters, func(i, j int) bool {
		a, b := res.Clusters[i], res.Clusters[j]
		if ao, bo := orders[a.ID], orders[b.ID]; ao != nil && bo != nil {
			return *ao < *bo
		} else if ao != nil || bo != nil {
			return ao != nil
		}
		if a.Current != b.Current {
			return a.Current
		}
		return a.Context < b.Context
	})
	return res, nil
}

// Reorder stores the cluster order. A setting write: no op row.
func (s *Service) Reorder(ctx context.Context, args ReorderArgs) (ClustersResult, error) {
	if len(args.IDs) == 0 {
		return ClustersResult{}, ipcerr.Required("ids")
	}
	seen := make(map[string]bool, len(args.IDs))
	for _, id := range args.IDs {
		if seen[id] {
			return ClustersResult{}, ipcerr.Contract("ids must be unique")
		}
		seen[id] = true
	}
	for _, id := range args.IDs {
		_, ok, err := s.store.Get(id)
		if err != nil {
			return ClustersResult{}, ipcerr.Internal(err.Error())
		}
		if !ok {
			return ClustersResult{}, unknownCluster()
		}
	}
	if err := s.store.Reorder(args.IDs); err != nil {
		return ClustersResult{}, ipcerr.Internal(err.Error())
	}
	s.emit.Emit(ChannelClusters, struct{}{})
	return s.Clusters(ctx)
}

// Status probes the API server. Cluster trouble comes back as a value; only an unknown id errors.
func (s *Service) Status(ctx context.Context, args StatusArgs) (Status, error) {
	if args.Refresh && args.ClusterID != "" {
		s.drop(args.ClusterID)
	}
	var st Status
	var probeErr error
	err := s.record(ctx, args.ClusterID, args.Background, StatusCommand, func(ctx context.Context, _ *OpNote) error {
		st, probeErr = s.probe(ctx, args.ClusterID)
		if probeErr != nil {
			return probeErr
		}
		if st.State == StatusUnavailable {
			return errors.New(st.Message)
		}
		return nil
	})
	if probeErr != nil {
		return Status{}, probeErr
	}
	if st.State != "" {
		return st, nil
	}
	return Status{}, err
}

func (s *Service) probe(ctx context.Context, clusterID string) (Status, error) {
	cs, err := s.client(clusterID)
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return Status{}, ie
	}
	if err != nil {
		return unavailable(err, ReasonConfig), nil
	}
	cctx, cancel := context.WithTimeout(ctx, statusTimeout)
	defer cancel()
	raw, err := cs.rest.Get().AbsPath("/version").Do(cctx).Raw()
	if err != nil {
		return unavailable(err, ReasonUnreachable), nil
	}
	var info version.Info
	if err := json.Unmarshal(raw, &info); err != nil {
		return unavailable(err, ReasonUnreachable), nil
	}
	return Status{State: StatusOK, ServerVersion: info.GitVersion}, nil
}

func unavailable(err error, fallback string) Status {
	reason := classify(err)
	if reason == "" {
		reason = fallback
	}
	return Status{State: StatusUnavailable, Reason: reason, Message: strings.TrimSpace(err.Error())}
}

const mcpDescriptionMax = 1000

func validApproval(a string) bool { return a == "prompt" || a == "allow" }

func validLevel(l string) bool { return l == "allow" || l == "prompt" || l == "deny" }

// fillLevels defaults an empty level: read allow, write and destructive prompt.
func fillLevels(l *ExecLevels) {
	for _, p := range []struct {
		v *string
		d string
	}{{&l.Read, "allow"}, {&l.Write, "prompt"}, {&l.Destructive, "prompt"}} {
		if *p.v == "" {
			*p.v = p.d
		}
	}
}

func validReview(r string) bool { return r == "inherit" || r == "review" || r == "send" }

// SetMcp validates and stores a cluster's MCP settings and returns what is stored.
func (s *Service) SetMcp(_ context.Context, args SetMcpArgs) (McpSettings, error) {
	if args.ClusterID == "" {
		return McpSettings{}, ipcerr.Required("clusterId")
	}
	m := args.Mcp
	if !validApproval(m.Approval) {
		return McpSettings{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.kubernetes.badMcpMode.error", map[string]string{"mode": m.Approval})
	}
	if m.Review == "" {
		m.Review = "inherit"
	}
	if !validReview(m.Review) {
		return McpSettings{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.kubernetes.badMcpReview.error", map[string]string{"review": m.Review})
	}
	fillLevels(&m.Exec)
	for _, l := range []string{m.Exec.Read, m.Exec.Write, m.Exec.Destructive} {
		if !validLevel(l) {
			return McpSettings{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.kubernetes.badMcpExecLevel.error", map[string]string{"level": l})
		}
	}
	if utf8.RuneCountInString(m.Description) > mcpDescriptionMax {
		return McpSettings{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.kubernetes.mcpDescriptionTooLong.error", map[string]string{"max": strconv.Itoa(mcpDescriptionMax)})
	}
	ok, err := s.store.SetMcp(args.ClusterID, m)
	if err != nil {
		return McpSettings{}, ipcerr.Internal(err.Error())
	}
	if !ok {
		return McpSettings{}, unknownCluster()
	}
	s.emit.Emit(ChannelClusters, struct{}{})
	return m, nil
}
