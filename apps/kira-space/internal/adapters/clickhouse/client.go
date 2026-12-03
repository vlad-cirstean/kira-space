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

// fixedSettings are URL params on every request, without output_format_json_* (readonly=1 refuses
// them).
var fixedSettings = map[string]string{
	"show_table_uuid_in_table_create_query_if_not_nil": "0",
	"date_time_output_format":                          "simple",
}

// defaultFormat is an HTTP parameter, not a setting: allowed under every profile.
const defaultFormat = "JSONCompactStringsEachRowWithNamesAndTypes"

// Handle is a plain *http.Client plus the target; no ClickHouse driver.
type Handle struct {
	Client          *http.Client
	URL             string
	Username        string
	Password        string
	DefaultDatabase string
	ReadOnly        bool
	// noEngineTimeout: set after the server refused timeout settings; the app timer enforces the
	// limit.
	noEngineTimeout atomic.Bool
	// profileReadonly is the profile's `readonly` setting (0, 1 or 2) read at Connect.
	profileReadonly atomic.Int32
	// probed is set once profileReadonly is known; until then no settings are sent.
	probed atomic.Bool
}

// settingsAllowed reports whether per-request settings may be sent (readonly=1 refuses them).
func (h *Handle) settingsAllowed() bool { return h.probed.Load() && h.profileReadonly.Load() != 1 }

// sendReadonly reports whether readonly=2 may be sent: only a readonly=0 profile can raise it.
func (h *Handle) sendReadonly() bool { return h.probed.Load() && h.profileReadonly.Load() == 0 }

type resolvedTarget struct {
	scheme   string
	host     string
	port     int
	database string
	username string
	password string
}

// targetFromURI parses host, port, database, username and password out of a connection URI.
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

// targetFromFields passes cfg's Host, Port, Database, Username and Password through.
func targetFromFields(cfg model.ResolvedConnectionConfig) (host, database, username, password *string, port *int) {
	return cfg.Host, cfg.Database, cfg.Username, cfg.Password, cfg.Port
}

// sslmode only distinguishes http from https here: require, verify-full and prefer all mean https.
func resolveScheme(options map[string]any) (string, error) {
	// Accept `prefer`: other engines do, and users share one connection-string style.
	_, sslEnabled, err := adapters.ParseSSLMode(options, "clickhouse", "require", "prefer", "verify-full")
	if err != nil {
		return "", err
	}
	if sslEnabled {
		return "https", nil
	}
	return "http", nil
}

// resolveTarget picks the URI or fields branch by cfg.Mode.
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

// dialTimeout/tlsHandshakeTimeout bound setup only: Client.Timeout covers the body and would fail
// long queries.
const (
	dialTimeout         = 10 * time.Second
	tlsHandshakeTimeout = 10 * time.Second
)

// OpenClient sets MaxIdleConnsPerHost to at least 2 so Cancel's KILL QUERY finds a free connection.
func OpenClient(cfg model.ResolvedConnectionConfig, log func(level, message string)) (*Handle, error) {
	target, err := resolveTarget(cfg, log)
	if err != nil {
		return nil, err
	}
	transport := &http.Transport{
		MaxIdleConnsPerHost: 4,
		DialContext:         (&net.Dialer{Timeout: dialTimeout}).DialContext,
		TLSHandshakeTimeout: tlsHandshakeTimeout,
		// The server buffers a gzip body, so the row cap never fires.
		DisableCompression: true,
	}
	client := &http.Client{Transport: transport}
	u := target.scheme + "://" + target.host + ":" + strconv.Itoa(target.port)
	return &Handle{
		Client: client, URL: u, Username: target.username, Password: target.password,
		DefaultDatabase: target.database, ReadOnly: cfg.ReadOnly,
	}, nil
}
