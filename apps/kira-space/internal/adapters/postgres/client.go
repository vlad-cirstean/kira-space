package postgres

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const (
	connectTimeout = 10 * time.Second
	maxConns       = 8
	// closeGrace bounds how long a Close waits for an op still holding the connection before it
	// closes the socket under that op.
	closeGrace = 10 * time.Second
	// cancelTimeout bounds one server-side cancel (side dial plus the cancel call): the op's
	// connection waits on it before release.
	cancelTimeout = 10 * time.Second
	// primaryKey is a key no real database name can collide with — NUL can't appear in a
	// Postgres identifier.
	primaryKey = "\x00primary"
)

// buildConfig is client.ts's buildClientConfig.
func buildConfig(cfg model.ResolvedConnectionConfig, database string, log func(level, message string)) (*pgx.ConnConfig, error) {
	var connConfig *pgx.ConnConfig
	// overrode records that Host/Port/TLSConfig were overridden. Default sslmode=prefer builds a TLS plus
	// plaintext fallback pair with PG* env host/port; an override touches only the primary, so clear
	// Fallbacks or a retry could use env host or plaintext.
	overrode := false
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		parsed, err := pgx.ParseConfig(*cfg.URI)
		if err != nil {
			return nil, err
		}
		connConfig = parsed
	} else {
		parsed, err := pgx.ParseConfig("")
		if err != nil {
			return nil, err
		}
		connConfig = parsed
		if cfg.Host != nil {
			connConfig.Host = *cfg.Host
			overrode = true
		}
		if cfg.Port != nil {
			connConfig.Port = uint16(*cfg.Port)
			overrode = true
		}
		if cfg.Username != nil {
			connConfig.User = *cfg.Username
		}
		if cfg.Password != nil {
			connConfig.Password = *cfg.Password
		}
	}
	switch {
	case database != "":
		connConfig.Database = database
	case cfg.Database != nil && *cfg.Database != "":
		connConfig.Database = *cfg.Database
	case connConfig.Database == "":
		// No explicit database anywhere: the wire protocol would default to the user name, failing with
		// "database \"<user>\" does not exist" for least-privilege roles.
		connConfig.Database = "postgres"
	}

	connConfig.ConnectTimeout = connectTimeout
	if connConfig.RuntimeParams == nil {
		connConfig.RuntimeParams = map[string]string{}
	}
	connConfig.RuntimeParams["application_name"] = "kira-studio"
	// The app cancels explicitly via pg_cancel_backend; a silent server-side statement_timeout
	// would make the stop button's contract a lie.
	connConfig.RuntimeParams["statement_timeout"] = "0"

	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "postgres", "require", "prefer", "verify-full", "verify-ca")
	if err != nil {
		return nil, err
	}
	if sslEnabled {
		switch sslmode {
		case "require", "prefer":
			connConfig.TLSConfig = &tls.Config{InsecureSkipVerify: true} //nolint:gosec // matches client.ts's own rejectUnauthorized:false for these two modes
			overrode = true
		case "verify-full":
			connConfig.TLSConfig = &tls.Config{ServerName: connConfig.Host}
			overrode = true
		// pgx already resolves verify-ca from a URI's ?sslmode=; the Options override must not refuse it.
		// InsecureSkipVerify plus a VerifyPeerCertificate chaining against system roots without hostname
		// check is the Go recipe for verify-CA-not-host.
		case "verify-ca":
			connConfig.TLSConfig = &tls.Config{
				InsecureSkipVerify: true, //nolint:gosec // hostname check is intentionally skipped; chain verification still runs below
				VerifyPeerCertificate: func(certs [][]byte, _ [][]*x509.Certificate) error {
					return verifyChainSkipHostname(certs, nil) // nil roots = the system trust store
				},
			}
			overrode = true
		}
	}

	if overrode {
		// No env-derived or downgraded fallback survives an override: pgconn retries Fallbacks on any non-auth error.
		connConfig.Fallbacks = nil
	}

	return connConfig, nil
}

// connEntry pairs a *pgx.Conn with the mutex serializing its use (pgx.Conn is not concurrency-safe; frames
// dispatch per goroutine). inFlight counts RunWithAbortRace goroutines, which return on cancel before they
// stop using conn; release must wait, or a detached ROLLBACK/COMMIT races them and wedges the connection.
type connEntry struct {
	conn  *pgx.Conn
	guard adapters.ConnGuard
}

// trackedConn embeds *pgx.Conn; track/waitInFlight expose the entry's inFlight WaitGroup.
type trackedConn struct {
	*pgx.Conn
	entry *connEntry
}

// track registers one RunWithAbortRace goroutine on this entry. Call synchronously where TrackQuery is
// called, before the goroutine starts; compose done into the goroutine's release.
func (c *trackedConn) track() (done func()) {
	return c.entry.guard.Track()
}

// running is the RunningQuery to track for a statement run on this connection.
func (c *trackedConn) running() RunningQuery {
	return RunningQuery{BackendPID: c.PgConn().PID(), Guard: &c.entry.guard}
}

// waitInFlight blocks until every tracked goroutine finished with the connection; detached cleanup
// (ROLLBACK, read-only COMMIT) calls it before conn.Exec.
func (c *trackedConn) waitInFlight() {
	c.entry.guard.WaitInFlight()
}

// verifyChainSkipHostname is the verify-ca check, split out so a test can pass a controlled root pool;
// roots == nil means system trust store.
func verifyChainSkipHostname(rawCerts [][]byte, roots *x509.CertPool) error {
	chain := make([]*x509.Certificate, 0, len(rawCerts))
	for _, raw := range rawCerts {
		cert, err := x509.ParseCertificate(raw)
		if err != nil {
			return err
		}
		chain = append(chain, cert)
	}
	if len(chain) == 0 {
		return adapters.T(adapters.CodeConnect, "backend.studio.adapter.serverCertificateMissing.body", nil, nil)
	}
	opts := x509.VerifyOptions{Roots: roots, Intermediates: x509.NewCertPool()}
	for _, cert := range chain[1:] {
		opts.Intermediates.AddCert(cert)
	}
	_, err := chain[0].Verify(opts)
	return err
}

// ConnSet is client.ts's ClientSet: one *pgx.Conn per (connection, database), never a pool
// (pg_cancel_backend needs a known backend pid). LRU and single-flight live in adapters.ConnSet; only Dial
// and eviction Close are dialect-specific.
type ConnSet struct {
	cfg model.ResolvedConnectionConfig
	log func(level, message string)

	inner *adapters.ConnSet[string, *connEntry]
}

// NewConnSet constructs a ConnSet for cfg.
func NewConnSet(cfg model.ResolvedConnectionConfig, log func(level, message string)) *ConnSet {
	s := &ConnSet{cfg: cfg, log: log}
	s.inner = adapters.NewConnSet(adapters.ConnSetOptions[string, *connEntry]{
		// key maps "" (primary) to primaryKey; dial wants the original, possibly empty database.
		Dial: func(ctx context.Context, key string) (*connEntry, error) {
			database := key
			if database == primaryKey {
				database = ""
			}
			return s.dial(ctx, database)
		},
		// Takes the victim's per-connection lock here; adapters.ConnSet's mu is already released when Close runs.
		Close: func(ctx context.Context, e *connEntry) {
			e.guard.CloseWithin(ctx, closeGrace, func() { _ = e.conn.Close(ctx) }, func() { _ = e.conn.PgConn().Conn().Close() })
		},
		Max:     maxConns,
		Primary: primaryKey,
	})
	return s
}

// Package-level var seam so a test can fake the dial with controlled delay and outcome.
var pgxConnect = pgx.ConnectConfig

// dial is the single-attempt dial, called with no lock held (a network round trip).
func (s *ConnSet) dial(ctx context.Context, database string) (*connEntry, error) {
	connConfig, err := buildConfig(s.cfg, database, s.log)
	if err != nil {
		return nil, mapError(err)
	}
	conn, err := pgxConnect(ctx, connConfig)
	if err != nil {
		return nil, mapError(err)
	}

	// Read-only is enforced by the server too (as ClickHouse readonly=2, SQLite mode=ro), covering console
	// Execute, which has no per-statement classifier.
	if s.cfg.ReadOnly {
		if _, err := conn.Exec(ctx, "SET default_transaction_read_only = on"); err != nil {
			_ = conn.Close(ctx)
			return nil, mapError(err)
		}
	}

	return &connEntry{conn: conn}, nil
}

// Acquire returns database's connection ("" is primary) and a release func to call exactly once. The lock
// spans the caller's whole op (mutate BEGIN...COMMIT, console run-all), or a racing Read could run inside
// the open transaction.
func (s *ConnSet) Acquire(ctx context.Context, database string) (*trackedConn, func(), error) {
	key := database
	if key == "" {
		key = primaryKey
	}
	for {
		entry, err := s.inner.Get(ctx, key)
		if err != nil {
			return nil, nil, err
		}
		if err := entry.guard.Lock(ctx); err != nil {
			return nil, nil, err
		}
		// An LRU eviction's own Close (adapters.ConnSet.Get's own doc comment) contends for this
		// same entry.mu, so it may already have closed entry.conn by the time this Lock succeeds.
		if current, ok := s.inner.Current(key); !ok || current != entry {
			entry.guard.Unlock()
			continue
		}
		// F5: a dead connection (a cancelled or broken query closed it) stays this key's entry
		// forever otherwise; drop it and dial a fresh one.
		if entry.conn.IsClosed() {
			entry.guard.Unlock()
			s.inner.Drop(ctx, key, entry)
			continue
		}
		return &trackedConn{Conn: entry.conn, entry: entry}, func() {
			// Hold the lock until every RunWithAbortRace goroutine finished with entry.conn and a Cancel
			// aimed at it was delivered.
			entry.guard.Release()
		}, nil
	}
}

// Primary acquires the primary (no explicit database override) connection.
func (s *ConnSet) Primary(ctx context.Context) (*trackedConn, func(), error) {
	return s.Acquire(ctx, "")
}

// CloseAll closes every open connection, taking each one's own lock first (P2 R2 — see the Close
// closure NewConnSet builds above).
func (s *ConnSet) CloseAll(ctx context.Context) {
	s.inner.CloseAll(ctx)
}
