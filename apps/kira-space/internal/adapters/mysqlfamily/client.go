package mysqlfamily

import (
	"context"
	"crypto/tls"
	"database/sql"
	"database/sql/driver"
	"net"
	"net/url"
	"strconv"
	"strings"
	"time"

	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const (
	connectTimeout = 10 * time.Second
	maxConns       = 8
	// closeGrace bounds Close's wait for an op holding the connection before the socket closes.
	closeGrace = 10 * time.Second
	// cancelTimeout bounds one server-side cancel (side dial plus KILL QUERY); the op's connection
	// waits on it.
	cancelTimeout = 10 * time.Second
	// primaryKey is a key no real database name can collide with.
	primaryKey = "\x00primary"
)

// applyFixedDefaults sets the options that never vary by connection config.
func applyFixedDefaults(mc *mysql.Config) {
	mc.Net = "tcp"
	// Client-side interpolation uses the text protocol: the driver returns the server's own bytes,
	// not re-typed values.
	mc.InterpolateParams = true
	mc.ParseTime = false
	mc.MultiStatements = false
	mc.AllowNativePasswords = true
	// Without CLIENT_FOUND_ROWS an unchanged UPDATE reports 0 rows, which AssertAffectedExactlyOne
	// rejects, rolling the batch back.
	mc.ClientFoundRows = true
	// Names this client in the server's session connect attributes.
	mc.ConnectionAttributes = "program_name:kira-studio"
	mc.Timeout = connectTimeout
}

// applyURIOptions fills address/credentials from the URI and maps known query keys into options.
func applyURIOptions(mc *mysql.Config, options map[string]any, uri string, log LogFunc) error {
	parsed, err := url.Parse(uri)
	if err != nil {
		return adapters.T(adapters.CodeConnect, "backend.studio.adapter.uriParseFailed.body", nil, err)
	}
	mc.Addr = parsed.Host
	if mc.Addr == "" {
		mc.Addr = "127.0.0.1:3306"
	} else if parsed.Port() == "" {
		mc.Addr += ":3306"
	}
	if u := parsed.User; u != nil {
		mc.User = u.Username()
		if pw, ok := u.Password(); ok {
			mc.Passwd = pw
		}
	}
	mc.DBName = strings.TrimPrefix(parsed.Path, "/")
	// Params become `SET <k> = <v>` at connect: translate known URI keys, drop and warn on the
	// rest.
	for key, values := range parsed.Query() {
		if len(values) == 0 {
			continue
		}
		switch key {
		case "sslmode":
			options["sslmode"] = values[0]
		default:
			if log != nil {
				log("warn", "mysql-family: ignoring unrecognized connection URI option \""+key+"\"")
			}
		}
	}
	return nil
}

// applyFieldsOptions fills mc's address/credentials from cfg's discrete fields form.
func applyFieldsOptions(mc *mysql.Config, cfg model.ResolvedConnectionConfig) {
	host := ""
	if cfg.Host != nil {
		host = *cfg.Host
	}
	port := 3306
	if cfg.Port != nil {
		port = *cfg.Port
	}
	mc.Addr = host + ":" + strconv.Itoa(port)
	if cfg.Username != nil {
		mc.User = *cfg.Username
	}
	if cfg.Password != nil {
		mc.Passwd = *cfg.Password
	}
	if cfg.Database != nil {
		mc.DBName = *cfg.Database
	}
}

// resolveOptions fills address/credentials from URI or fields and returns cfg.Options plus known
// URI query keys.
func resolveOptions(mc *mysql.Config, cfg model.ResolvedConnectionConfig, database string, log LogFunc) (map[string]any, error) {
	// options is what applyTLS reads: cfg.Options, plus the URI query string in URI mode.
	options := map[string]any{}
	for k, v := range cfg.Options {
		options[k] = v
	}

	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		if err := applyURIOptions(mc, options, *cfg.URI, log); err != nil {
			return nil, err
		}
	} else {
		applyFieldsOptions(mc, cfg)
	}
	if database != "" {
		mc.DBName = database
	}
	return options, nil
}

// applyTLS sets mc.TLSConfig from sslmode, registering one idempotent shared config per mode.
func applyTLS(mc *mysql.Config, options map[string]any) error {
	sslmode, sslEnabled, err := adapters.ParseSSLMode(options, "mysql-family", "require", "prefer", "verify-full")
	if err != nil {
		return err
	}
	if !sslEnabled {
		return nil
	}
	switch sslmode {
	case "require", "prefer":
		// The "require"/"prefer" tls.Config is connection-independent; one fixed name keeps
		// BuildConfig leak-free.
		const tlsName = "kira-mysql-insecure-skip-verify"
		if err := mysql.RegisterTLSConfig(tlsName, &tls.Config{InsecureSkipVerify: true}); err != nil { //nolint:gosec // matches client.ts's own rejectUnauthorized:false for these two modes
			return err
		}
		mc.TLSConfig = tlsName
	case "verify-full":
		// Keyed on ServerName: registry size is bounded by distinct hosts, not connection records.
		serverName := parseHost(mc.Addr)
		tlsName := "kira-mysql-verify-full:" + serverName
		if err := mysql.RegisterTLSConfig(tlsName, &tls.Config{ServerName: serverName}); err != nil {
			return err
		}
		mc.TLSConfig = tlsName
	}
	return nil
}

// BuildConfig builds the driver config; a non-empty database overrides cfg's (side database Get()
// call).
func BuildConfig(cfg model.ResolvedConnectionConfig, database string, profile Profile, log LogFunc) (*mysql.Config, error) {
	mc := mysql.NewConfig()
	applyFixedDefaults(mc)

	options, err := resolveOptions(mc, cfg, database, log)
	if err != nil {
		return nil, err
	}

	if err := applyTLS(mc, options); err != nil {
		return nil, err
	}

	profile.ApplyEngineOptions(mc, cfg, log)

	return mc, nil
}

// parseHost extracts the bare host from "host:port" for a TLS ServerName.
func parseHost(addr string) string {
	host, _, err := net.SplitHostPort(addr)
	if err != nil {
		// A port-less address passes through unchanged.
		return addr
	}
	return host
}

// connEntry serializes a pinned *sql.Conn; cleanup waits on inFlight or exceeds the 5s cleanupCtx.
type connEntry struct {
	db       *sql.DB
	conn     *sql.Conn
	threadID uint32
	// netConn is the socket under conn, kept so Close can unblock a stuck reader.
	netConn net.Conn
	guard   adapters.ConnGuard
}

// alive reports whether the driver still deems the pinned connection usable; a test entry without
// one is alive.
func (e *connEntry) alive() bool {
	if e.conn == nil {
		return true
	}
	err := e.conn.Raw(func(dc any) error {
		if v, ok := dc.(driver.Validator); ok && !v.IsValid() {
			return driver.ErrBadConn
		}
		return nil
	})
	return err == nil
}

// ConnSet holds one *sql.DB per (connection, database), SetMaxOpenConns(1); LRU and single-flight
// come from adapters.ConnSet.
type ConnSet struct {
	cfg     model.ResolvedConnectionConfig
	profile Profile
	log     LogFunc

	inner *adapters.ConnSet[string, *connEntry]
}

// NewConnSet constructs a ConnSet for cfg.
func NewConnSet(cfg model.ResolvedConnectionConfig, profile Profile, log LogFunc) *ConnSet {
	s := &ConnSet{cfg: cfg, profile: profile, log: log}
	s.inner = adapters.NewConnSet(adapters.ConnSetOptions[string, *connEntry]{
		// key maps "" (primary) to primaryKey for the LRU map; dial wants the original, possibly
		// empty database.
		Dial: func(ctx context.Context, key string) (*connEntry, error) {
			database := key
			if database == primaryKey {
				database = ""
			}
			return s.dial(ctx, database)
		},
		// The wait is bounded; a holder stuck on a dead socket gets the socket closed.
		Close: func(ctx context.Context, e *connEntry) {
			e.guard.CloseWithin(ctx, closeGrace, func() {
				_ = e.conn.Close()
				_ = e.db.Close()
			}, func() {
				if e.netConn != nil {
					_ = e.netConn.Close()
				}
			})
		},
		Max:     maxConns,
		Primary: primaryKey,
	})
	return s
}

// Entry is a pinned connection plus its server thread id, cached at Acquire.
type Entry struct {
	*sql.Conn
	ThreadID uint32
	entry    *connEntry
}

// track registers one RunWithAbortRace background goroutine against this connection's own entry.
func (e Entry) track() (done func()) {
	return e.entry.guard.Track()
}

// running is the RunningQuery to track for a statement run on this connection.
func (e Entry) running() RunningQuery {
	return RunningQuery{ThreadID: e.ThreadID, Guard: &e.entry.guard}
}

// waitInFlight blocks until RunWithAbortRace goroutines stop using the connection; detached cleanup
// calls it first.
func (e Entry) waitInFlight() {
	e.entry.guard.WaitInFlight()
}

// mysqlNewConnector is a seam so a test can fake the dial.
var mysqlNewConnector = mysql.NewConnector

// dial is the single-attempt dial, called with no lock held (network round trip).
func (s *ConnSet) dial(ctx context.Context, database string) (*connEntry, error) {
	mc, err := BuildConfig(s.cfg, database, s.profile, s.log)
	if err != nil {
		return nil, err
	}
	// The driver's own dial, wrapped only to keep the socket for Close's force path.
	var captured net.Conn
	var dialer net.Dialer
	mc.DialFunc = func(ctx context.Context, network, addr string) (net.Conn, error) {
		c, err := dialer.DialContext(ctx, network, addr)
		if err == nil {
			captured = c
		}
		return c, err
	}
	connector, err := mysqlNewConnector(mc)
	if err != nil {
		return nil, mapError(err)
	}
	db := sql.OpenDB(connector)
	db.SetMaxOpenConns(1)
	db.SetMaxIdleConns(1)
	conn, err := db.Conn(ctx)
	if err != nil {
		_ = db.Close()
		return nil, mapError(err)
	}
	var threadID uint32
	if err := conn.QueryRowContext(ctx, "SELECT CONNECTION_ID()").Scan(&threadID); err != nil {
		_ = conn.Close()
		_ = db.Close()
		return nil, mapError(err)
	}

	// The server enforces read-only too, covering console Execute, which has no per-statement
	// classifier.
	if s.cfg.ReadOnly {
		if _, err := conn.ExecContext(ctx, "SET SESSION TRANSACTION READ ONLY"); err != nil {
			_ = conn.Close()
			_ = db.Close()
			return nil, mapError(err)
		}
	}

	return &connEntry{db: db, conn: conn, threadID: threadID, netConn: captured}, nil
}

// Acquire returns database's connection ("" is primary) and a release to call once; the lock spans
// the op.
func (s *ConnSet) Acquire(ctx context.Context, database string) (Entry, func(), error) {
	key := database
	if key == "" {
		key = primaryKey
	}
	for {
		entry, err := s.inner.Get(ctx, key)
		if err != nil {
			return Entry{}, nil, err
		}
		if err := entry.guard.Lock(ctx); err != nil {
			return Entry{}, nil, err
		}
		// An eviction's Close contends for entry.mu, so entry.conn may already be closed once Lock
		// succeeds.
		if current, ok := s.inner.Current(key); !ok || current != entry {
			entry.guard.Unlock()
			continue
		}
		// A dead connection (driver-closed after a cancelled or broken query) is dropped and
		// redialed.
		if !entry.alive() {
			entry.guard.Unlock()
			s.inner.Drop(ctx, key, entry)
			continue
		}
		return Entry{Conn: entry.conn, ThreadID: entry.threadID, entry: entry}, func() {
			// Hold the lock until RunWithAbortRace goroutines finish with entry.conn and its Cancel
			// is delivered.
			entry.guard.Release()
		}, nil
	}
}

// Primary acquires the primary (no explicit database override) connection.
func (s *ConnSet) Primary(ctx context.Context) (Entry, func(), error) {
	return s.Acquire(ctx, "")
}

// CloseAll closes every open connection, taking each one's own lock first.
func (s *ConnSet) CloseAll(ctx context.Context) {
	s.inner.CloseAll(ctx)
}
