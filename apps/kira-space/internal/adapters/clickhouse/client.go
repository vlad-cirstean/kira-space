package clickhouse

import (
	"net"
	"net/http"
	"net/url"
	"strconv"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// fixedSettings travel as URL query parameters on every request. `readonly` is sent per request by
// query.go, never on KILL QUERY. output_format_json_* are absent: a readonly=1 profile refuses them;
// catalog SQL casts 64-bit columns with toString.
var fixedSettings = map[string]string{
	"show_table_uuid_in_table_create_query_if_not_nil": "0",
	"date_time_output_format":                          "simple",
}

// defaultFormat is an HTTP parameter, not a setting: allowed under every profile.
const defaultFormat = "JSONCompactStringsEachRowWithNamesAndTypes"

// Handle is client.ts's ClickHouseHandle — B11: a plain *http.Client, no ClickHouse driver at all.
type Handle struct {
	Client          *http.Client
	URL             string
	Username        string
	Password        string
	DefaultDatabase string
	ReadOnly        bool
	// noEngineTimeout is set once the server refused the timeout settings (a readonly=1 profile):
	// later requests skip them and the adapter's app timer enforces the limit.
	noEngineTimeout atomic.Bool
	// profileReadonly is the profile's `readonly` setting (0, 1 or 2) read at Connect.
	profileReadonly atomic.Int32
	// probed is set once profileReadonly is known; until then no settings are sent.
	probed atomic.Bool
}

// settingsAllowed reports whether per-request settings may be sent: probed, and not a readonly=1
// profile (which refuses any settings change).
func (h *Handle) settingsAllowed() bool { return h.probed.Load() && h.profileReadonly.Load() != 1 }

// sendReadonly reports whether the per-request readonly=2 may be sent: only a readonly=0 profile
// can raise it (readonly=2 is sticky, readonly=1 refuses the change).
func (h *Handle) sendReadonly() bool { return h.probed.Load() && h.profileReadonly.Load() == 0 }

type resolvedTarget struct {
	scheme   string
	host     string
	port     int
	database string
	username string
	password string
}

// targetFromURI is resolveTarget's own URI-parse branch (cfg.Mode == "uri"): host/port/database/
// username/password out of a parsed connection URI.
func targetFromURI(rawURI string) (host, database, username, password *string, port *int, err error) {
	u, err := url.Parse(rawURI)
	if err != nil {
		return nil, nil, nil, nil, nil, adapters.T(adapters.CodeConnect, "backend.studio.adapter.uriParseFailed.body", nil, err)
	}
	h := u.Hostname()
	host = &h
	if p := u.Port(); p != "" {
		if n, perr := parsePort(p); perr == nil {
			port = &n
		}
	}
	d := u.Path
	if len(d) > 0 && d[0] == '/' {
		d = d[1:]
	}
	if d != "" {
		database = &d
	}
	if u.User != nil {
		un := u.User.Username()
		username = &un
		if pw, ok := u.User.Password(); ok {
			password = &pw
		}
	}
	return host, database, username, password, port, nil
}

// targetFromFields is resolveTarget's own fields-mode branch: cfg's Host/Port/Database/Username/
// Password fields, passed straight through.
func targetFromFields(cfg model.ResolvedConnectionConfig) (host, database, username, password *string, port *int) {
	return cfg.Host, cfg.Database, cfg.Username, cfg.Password, cfg.Port
}

// sslmode only distinguishes http from https here: require, verify-full and prefer all mean https.
func resolveScheme(options map[string]any) (string, error) {
	// `prefer` is valid for every other engine; ClickHouse rejecting it broke users carrying one
	// connection-string style across engines (no fields-mode sslmode UI).
	_, sslEnabled, err := adapters.ParseSSLMode(options, "clickhouse", "require", "prefer", "verify-full")
	if err != nil {
		return "", err
	}
	if sslEnabled {
		return "https", nil
	}
	return "http", nil
}

// resolveTarget is client.ts's own.
func resolveTarget(cfg model.ResolvedConnectionConfig, log func(level, message string)) (resolvedTarget, error) {
	var host, database, username, password *string
	var port *int
	var err error

	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		host, database, username, password, port, err = targetFromURI(*cfg.URI)
		if err != nil {
			return resolvedTarget{}, err
		}
	} else {
		host, database, username, password, port = targetFromFields(cfg)
	}
	if host == nil || *host == "" {
		return resolvedTarget{}, adapters.T(adapters.CodeConnect, "backend.studio.adapter.hostMissing.body", nil, nil)
	}

	scheme, err := resolveScheme(cfg.Options)
	if err != nil {
		return resolvedTarget{}, err
	}

	target := resolvedTarget{scheme: scheme, host: *host, port: 8123, database: "default"}
	if port != nil {
		target.port = *port
	}
	if database != nil && *database != "" {
		target.database = *database
	}
	if username != nil {
		target.username = *username
	}
	if password != nil {
		target.password = *password
	}
	return target, nil
}

func parsePort(s string) (int, error) {
	n := 0
	for _, c := range s {
		if c < '0' || c > '9' {
			return 0, adapters.T(adapters.CodeConnect, "backend.studio.adapter.portInvalid.body", nil, nil)
		}
		n = n*10 + int(c-'0')
	}
	return n, nil
}

// dialTimeout/tlsHandshakeTimeout bound setup only: http.Client.Timeout covers the body and would fail long
// queries client-side without KILL QUERY. Cancellation is ctx-driven (query.go).
const (
	dialTimeout         = 10 * time.Second
	tlsHandshakeTimeout = 10 * time.Second
)

// OpenClient: MaxIdleConnsPerHost is at least 2 so Cancel's KILL QUERY always has a free pooled connection.
func OpenClient(cfg model.ResolvedConnectionConfig, log func(level, message string)) (*Handle, error) {
	target, err := resolveTarget(cfg, log)
	if err != nil {
		return nil, err
	}
	transport := &http.Transport{
		MaxIdleConnsPerHost: 4,
		DialContext:         (&net.Dialer{Timeout: dialTimeout}).DialContext,
		TLSHandshakeTimeout: tlsHandshakeTimeout,
		// Server buffers a gzip body, so a late-emitting read sends nothing and the row cap never fires.
		DisableCompression: true,
	}
	client := &http.Client{Transport: transport}
	u := target.scheme + "://" + target.host + ":" + strconv.Itoa(target.port)
	return &Handle{
		Client: client, URL: u, Username: target.username, Password: target.password,
		DefaultDatabase: target.database, ReadOnly: cfg.ReadOnly,
	}, nil
}
