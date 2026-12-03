package redis

import (
	"context"
	"crypto/tls"
	"net"
	"net/url"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	goredis "github.com/redis/go-redis/v9"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const (
	connectTimeout = 10 * time.Second
	maxConnections = 8
	defaultDBIndex = 0
)

type connectFields struct {
	host      string
	port      int
	username  string
	password  string
	tlsConfig *tls.Config // nil means no TLS
	poolSize  int         // 0 means the go-redis default
}

// resolveFields reads host, port, credentials, TLS and pool size from the config.
func resolveFields(cfg model.ResolvedConnectionConfig, log func(level, message string)) (connectFields, int, error) {
	var host, username, password, database string
	var port int
	// uriWantsTLS is true only for the `rediss://` scheme.
	uriWantsTLS := false

	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		u, err := url.Parse(*cfg.URI)
		if err != nil {
			return connectFields{}, 0, adapters.T(adapters.CodeConnect, "backend.studio.adapter.uriParseFailed.body", nil, err)
		}
		uriWantsTLS = u.Scheme == "rediss"
		host = u.Hostname()
		if p := u.Port(); p != "" {
			port, _ = strconv.Atoi(p)
		}
		if u.User != nil {
			username = u.User.Username()
			password, _ = u.User.Password()
		}
		database = strings.TrimPrefix(u.Path, "/")
	} else {
		if cfg.Host != nil {
			host = *cfg.Host
		}
		if cfg.Port != nil {
			port = *cfg.Port
		}
		if cfg.Username != nil {
			username = *cfg.Username
		}
		if cfg.Password != nil {
			password = *cfg.Password
		}
		if cfg.Database != nil {
			database = *cfg.Database
		}
	}
	if host == "" {
		host = "localhost"
	}
	if port == 0 {
		port = 6379
	}

	var tlsConfig *tls.Config
	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "redis", "require", "prefer", "verify-full", "verify-none", "insecure")
	if err != nil {
		return connectFields{}, 0, err
	}
	switch {
	// require/prefer/verify-full verify like Kafka; unverified accepts any certificate.
	case sslEnabled && adapters.SkipsVerification(sslmode):
		tlsConfig = &tls.Config{InsecureSkipVerify: true} //nolint:gosec // explicit opt-out, not the default
	case sslEnabled:
		tlsConfig = &tls.Config{ServerName: host}
	case uriWantsTLS:
		tlsConfig = &tls.Config{ServerName: host}
	}

	defaultDbIndex := defaultDBIndex
	if trimmed := strings.TrimSpace(database); trimmed != "" {
		if n, err := strconv.Atoi(trimmed); err == nil && n >= 0 {
			defaultDbIndex = n
		}
	}

	fields := connectFields{host: host, port: port, username: username, password: password, tlsConfig: tlsConfig}
	if adapters.IsLaneConfig(cfg.Options) {
		fields.poolSize = adapters.LanePoolSize
	}
	return fields, defaultDbIndex, nil
}

// dbConnectionSet: one *redis.Client per db index with DB baked in; pooling is adapters.ConnSet.
type dbConnectionSet struct {
	fields         connectFields
	defaultDbIndex int
	log            func(level, message string)

	inner *adapters.ConnSet[int, *clientEntry]
	// closing is set before inner.CloseAll so Disconnect force-closes entries other ops still hold.
	closing atomic.Bool

	cmdMu   sync.Mutex
	cmdInfo map[string]*goredis.CommandInfo
	subInfo map[string]bool
}

// clientEntry counts ops on one client so eviction closes only after the last release.
type clientEntry struct {
	client *goredis.Client

	mu      sync.Mutex
	refs    int
	retired bool
}

func (e *clientEntry) acquire() bool {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.retired {
		return false
	}
	e.refs++
	return true
}

func (e *clientEntry) release() {
	e.mu.Lock()
	e.refs--
	closeNow := e.retired && e.refs == 0
	e.mu.Unlock()
	if closeNow {
		_ = e.client.Close()
	}
}

// retire marks the entry evicted; closes now, or on last release unless force.
func (e *clientEntry) retire(force bool) {
	e.mu.Lock()
	e.retired = true
	closeNow := force || e.refs == 0
	e.mu.Unlock()
	if closeNow {
		_ = e.client.Close()
	}
}

func newDbConnectionSet(fields connectFields, defaultDbIndex int, log func(level, message string)) *dbConnectionSet {
	s := &dbConnectionSet{fields: fields, defaultDbIndex: defaultDbIndex, log: log}
	s.inner = adapters.NewConnSet(adapters.ConnSetOptions[int, *clientEntry]{
		Dial: s.dial,
		// go-redis clients are concurrency-safe and pool themselves: no lock, close waits for last
		// user.
		Close:   func(_ context.Context, e *clientEntry) { e.retire(s.closing.Load()) },
		Max:     maxConnections,
		Primary: defaultDbIndex,
	})
	return s
}

// redisPing is a var so tests can fake delay; NewClient dials lazily, Ping does.
var redisPing = func(ctx context.Context, client *goredis.Client) error {
	return client.Ping(ctx).Err()
}

// dial is get()'s single dial attempt, split out so get() holds no lock.
func (s *dbConnectionSet) dial(ctx context.Context, dbIndex int) (*clientEntry, error) {
	opts := &goredis.Options{
		// net.JoinHostPort brackets an IPv6 literal; a bare "%s:%d" produces an invalid address.
		Addr:     net.JoinHostPort(s.fields.host, strconv.Itoa(s.fields.port)),
		Username: s.fields.username,
		Password: s.fields.password,
		DB:       dbIndex,
		// ClientName dropped: SETNAME needs ACL privilege and go-redis cannot tolerate failure.
		DialTimeout: connectTimeout,
		// RESP2, not go-redis's RESP3 default: readers expect HGETALL/CONFIG GET as flat arrays.
		Protocol: 2,
		PoolSize: s.fields.poolSize,
	}
	if s.fields.tlsConfig != nil {
		opts.TLSConfig = s.fields.tlsConfig
	}
	client := goredis.NewClient(opts)
	// go-redis reads ignore ctx, so closing the client fails a cancelled dial's pending read.
	pingErr := make(chan error, 1)
	go func() { pingErr <- redisPing(ctx, client) }()
	select {
	case err := <-pingErr:
		if err != nil {
			_ = client.Close()
			return nil, mapError(err)
		}
	case <-ctx.Done():
		_ = client.Close()
		return nil, adapters.CheckCancelled(ctx)
	}
	return &clientEntry{client: client}, nil
}

// get returns dbIndex's connection, dialing if absent; the caller must call release.
func (s *dbConnectionSet) get(ctx context.Context, dbIndex int) (*goredis.Client, func(), error) {
	for {
		e, err := s.inner.Get(ctx, dbIndex)
		if err != nil {
			return nil, nil, err
		}
		// Evicted between Get and acquire: the next Get dials a fresh entry.
		if e.acquire() {
			return e.client, e.release, nil
		}
	}
}

func (s *dbConnectionSet) primary(ctx context.Context) (*goredis.Client, func(), error) {
	return s.get(ctx, s.defaultDbIndex)
}

// isReadOnlyCommand asks Redis's COMMAND table, authoritative for Lua and admin; unknown counts as
// write.
func (s *dbConnectionSet) isReadOnlyCommand(ctx context.Context, client *goredis.Client, name string, args []string) bool {
	s.cmdMu.Lock()
	defer s.cmdMu.Unlock()
	if s.cmdInfo == nil {
		info, err := client.Command(ctx).Result()
		if err != nil {
			// Can't consult the table — fail closed rather than let an unverifiable command run.
			return false
		}
		s.cmdInfo = info
	}
	info, ok := s.cmdInfo[strings.ToLower(name)]
	if !ok {
		return false
	}
	if info.ReadOnly {
		return true
	}
	// A container command (XINFO, OBJECT) holds flags per subcommand, so ask `container|sub`.
	if len(info.Flags) == 0 && len(args) > 0 {
		return s.subcommandReadOnly(ctx, client, strings.ToLower(name)+"|"+strings.ToLower(args[0]))
	}
	return false
}

// subcommandReadOnly looks up container subcommands with cmdMu held; failures count as writes,
// uncached.
func (s *dbConnectionSet) subcommandReadOnly(ctx context.Context, client *goredis.Client, full string) bool {
	if v, ok := s.subInfo[full]; ok {
		return v
	}
	reply, err := client.Do(ctx, "COMMAND", "INFO", full).Slice()
	if err != nil || len(reply) != 1 {
		return false
	}
	readOnly := false
	if entry, ok := reply[0].([]any); ok && len(entry) > 2 {
		if flags, ok := entry[2].([]any); ok {
			for _, f := range flags {
				if str, ok := f.(string); ok && str == "readonly" {
					readOnly = true
				}
			}
		}
	}
	if s.subInfo == nil {
		s.subInfo = make(map[string]bool)
	}
	s.subInfo[full] = readOnly
	return readOnly
}

func (s *dbConnectionSet) closeAll() {
	s.closing.Store(true)
	s.inner.CloseAll(context.Background())
}

// connectRedis opens the connection set and probes it.
func connectRedis(ctx context.Context, cfg model.ResolvedConnectionConfig, log func(level, message string)) (*dbConnectionSet, int, error) {
	fields, defaultDbIndex, err := resolveFields(cfg, log)
	if err != nil {
		return nil, 0, err
	}
	set := newDbConnectionSet(fields, defaultDbIndex, log)
	_, release, err := set.primary(ctx) // eagerly validates the connection
	if err != nil {
		return nil, 0, err
	}
	release()
	return set, defaultDbIndex, nil
}
