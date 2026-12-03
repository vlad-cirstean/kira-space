package datagrip

import (
	"net/url"
	"os"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// defaultPort mirrors packages/shared/domain/connection.ts's DEFAULT_PORT; kept as a separate Go copy.
var defaultPort = map[string]int{
	"postgres":   5432,
	"mariadb":    3306,
	"mysql":      3306,
	"clickhouse": 8123,
	"mongodb":    27017,
	"redis":      6379,
}

// dbmsToKind is signal 1: DataGrip's detected DBMS, the strongest when present.
var dbmsToKind = map[string]string{
	"POSTGRES":   "postgres",
	"MYSQL":      "mysql",
	"MARIADB":    "mariadb",
	"SQLITE":     "sqlite",
	"CLICKHOUSE": "clickhouse",
	"MONGO":      "mongodb",
	"REDIS":      "redis",
}

// driverFamilyToKind implements signal 2 — everything in <driver-ref> before the first '.'.
var driverFamilyToKind = map[string]string{
	"postgresql": "postgres",
	"mysql":      "mysql",
	"mariadb":    "mariadb",
	"sqlite":     "sqlite",
	"clickhouse": "clickhouse",
	"mongo":      "mongodb",
	"redis":      "redis",
}

// urlSchemeToKind is signal 3: literal <jdbc-url> prefixes, since "jdbc:ch:" has no driver-ref family and mongo/redis URLs are not always jdbc:-prefixed.
var urlSchemePrefixes = []struct {
	prefix string
	kind   string
}{
	{"jdbc:postgresql:", "postgres"},
	{"jdbc:mysql:", "mysql"},
	{"jdbc:mariadb:", "mariadb"},
	{"jdbc:sqlite:", "sqlite"},
	{"jdbc:clickhouse:", "clickhouse"},
	{"jdbc:ch:", "clickhouse"},
	{"jdbc:mongodb:", "mongodb"},
	{"mongodb://", "mongodb"},
	{"mongodb+srv://", "mongodb"},
	{"jdbc:redis:", "redis"},
	{"redis://", "redis"},
	{"rediss://", "redis"},
}

// driverFamily is the <driver-ref> part before the first '.', e.g. "mysql.8" gives "mysql".
func driverFamily(driverRef string) string {
	family, _, _ := strings.Cut(driverRef, ".")
	return family
}

// mapEngine is a three-signal cascade, first hit wins. ok is false when nothing matches; label is what the caller quotes in the unsupported-engine reason.
func mapEngine(ds DataSource) (kind string, ok bool, label string) {
	if ds.DBMS != "" {
		if k, hit := dbmsToKind[ds.DBMS]; hit {
			return k, true, ""
		}
	}
	if ds.DriverRef != "" {
		if k, hit := driverFamilyToKind[driverFamily(ds.DriverRef)]; hit {
			return k, true, ""
		}
	}
	for _, s := range urlSchemePrefixes {
		if strings.HasPrefix(ds.JDBCURL, s.prefix) {
			return s.kind, true, ""
		}
	}
	switch {
	case ds.DriverRef != "":
		return "", false, ds.DriverRef
	case ds.DBMS != "":
		return "", false, ds.DBMS
	default:
		// The label may carry "user:password@host" userinfo and crosses the bridge verbatim, so redact it.
		return "", false, redactURLCredentials(ds.JDBCURL)
	}
}

// expandMacros expands $PROJECT_DIR$ and $ProjectFileDir$ to projectDir and $USER_HOME$ to the home directory.
func expandMacros(raw, projectDir string) string {
	out := strings.ReplaceAll(raw, "$PROJECT_DIR$", projectDir)
	out = strings.ReplaceAll(out, "$ProjectFileDir$", projectDir)
	if strings.Contains(out, "$USER_HOME$") {
		home, err := os.UserHomeDir()
		if err == nil {
			out = strings.ReplaceAll(out, "$USER_HOME$", home)
		}
	}
	return out
}

// ResolvedFields is the field mapping Apply needs to build one importable row.
type ResolvedFields struct {
	Kind     string
	Host     *string
	Port     *int
	Database *string
	Username *string
	// Password/FromURL: a password from the JDBC URL's own userinfo (configured-by-url), used with no credential-store lookup.
	Password *string
	FromURL  bool
}

// resolveFields maps ds to fields. skipCode is one of four "no row" reasons when ok is false; every other code concerns the password.
func resolveFields(ds DataSource, projectDir string) (fields ResolvedFields, ok bool, skipCode string, skipDetail string) {
	kind, mapped, label := mapEngine(ds)
	if !mapped {
		return ResolvedFields{}, false, ReasonUnsupportedEngine, label
	}
	fields.Kind = kind

	if strings.TrimSpace(ds.JDBCURL) == "" {
		return ResolvedFields{}, false, ReasonNoJDBCURL, ""
	}
	expanded := expandMacros(ds.JDBCURL, projectDir)

	if kind == "sqlite" {
		path := stripJDBCPrefix(expanded, "jdbc:sqlite:")
		path = strings.TrimSpace(path)
		if path == "" {
			return ResolvedFields{}, false, ReasonNoJDBCURL, ""
		}
		if !strings.HasPrefix(path, "/") {
			return ResolvedFields{}, false, ReasonSQLitePathNotAbsolute, path
		}
		fields.Database = &path
		fields.Username = optionalString(ds.Username)
		applyConfiguredByURLPassword(&fields, ds, expanded)
		return fields, true, "", ""
	}

	rest := expanded
	rest = stripAnyJDBCPrefix(rest)
	if strings.Contains(rest, "mongodb+srv://") {
		// expanded may carry userinfo credentials and crosses the bridge verbatim, so redact it.
		return ResolvedFields{}, false, ReasonUnrepresentableURL, redactURLCredentials(expanded)
	}

	u, err := url.Parse(rest)
	if err != nil || u.Host == "" {
		// expanded may carry userinfo credentials and crosses the bridge verbatim, so redact it.
		return ResolvedFields{}, false, ReasonUnrepresentableURL, redactURLCredentials(expanded)
	}
	if strings.Contains(u.Host, ",") {
		// A multi-host URL cannot round-trip to single-host fields; redact expanded, which crosses the bridge.
		return ResolvedFields{}, false, ReasonUnrepresentableURL, redactURLCredentials(expanded)
	}

	host := u.Hostname()
	if host == "" {
		// expanded may carry userinfo credentials and crosses the bridge verbatim, so redact it.
		return ResolvedFields{}, false, ReasonUnrepresentableURL, redactURLCredentials(expanded)
	}
	fields.Host = &host

	if portStr := u.Port(); portStr != "" {
		if p, perr := strconv.Atoi(portStr); perr == nil {
			fields.Port = &p
		}
	}
	if fields.Port == nil {
		if p, hasDefault := defaultPort[kind]; hasDefault {
			fields.Port = &p
		} else {
			// Unreached today (every mappable kind has a default); a named guard beats a nil port hitting Input.Validate.
			return ResolvedFields{}, false, ReasonNoJDBCURL, expanded
		}
	}

	if db := strings.TrimPrefix(u.Path, "/"); db != "" {
		fields.Database = &db
	}
	fields.Username = optionalString(ds.Username)
	applyConfiguredByURLPassword(&fields, ds, expanded)
	// A URL userinfo username only fills in when the local file has no <user-name>, which is more authoritative.
	if u.User != nil && fields.Username == nil {
		if name := u.User.Username(); name != "" {
			fields.Username = &name
		}
	}
	return fields, true, "", ""
}

// applyConfiguredByURLPassword handles a <configured-by-url> source whose JDBC URL carries user:password@, needing no credential store.
func applyConfiguredByURLPassword(fields *ResolvedFields, ds DataSource, expanded string) {
	if !ds.ConfiguredByURL {
		return
	}
	rest := stripAnyJDBCPrefix(expanded)
	u, err := url.Parse(rest)
	if err != nil || u.User == nil {
		return
	}
	if pw, hasPw := u.User.Password(); hasPw && pw != "" {
		fields.Password = &pw
		fields.FromURL = true
	}
}

// redactURLCredentials masks userinfo and credential-looking query parameters so a quoted URL never leaks a password. After "://" everything up to the next '@' is authority, so a raw '/', '?' or '#' there means an unencoded password; over-redacting is fine. Without "://" an '@' in a bare path stays.
func redactURLCredentials(raw string) string {
	return redactQueryCredentials(redactUserinfo(raw))
}

// redactUserinfo is redactURLCredentials' own userinfo half.
func redactUserinfo(raw string) string {
	at := strings.LastIndex(raw, "@")
	if at == -1 {
		return raw
	}
	schemeEnd := strings.LastIndex(raw[:at], "://")
	if schemeEnd == -1 {
		userinfo := raw[:at]
		if userinfo == "" || strings.ContainsAny(userinfo, "/?#") {
			return raw
		}
		return "REDACTED" + raw[at:]
	}
	start := schemeEnd + len("://")
	if raw[start:at] == "" {
		return raw
	}
	return raw[:start] + "REDACTED" + raw[at:]
}

// credentialQueryKeys are the case-insensitive key substrings treated as credentials.
var credentialQueryKeys = []string{"pass", "pwd", "secret", "token"}

// redactQueryCredentials masks the value of every query parameter (raw's first '?' to its next '#',
// or to its end) whose key contains one of credentialQueryKeys, case-insensitively.
func redactQueryCredentials(raw string) string {
	q := strings.IndexByte(raw, '?')
	if q < 0 {
		return raw
	}
	query := raw[q+1:]
	fragment := ""
	if h := strings.IndexByte(query, '#'); h >= 0 {
		query, fragment = query[:h], query[h:]
	}
	if query == "" {
		return raw
	}

	pairs := strings.Split(query, "&")
	for i, pair := range pairs {
		eq := strings.IndexByte(pair, '=')
		if eq < 0 {
			continue
		}
		key, value := pair[:eq], pair[eq+1:]
		if value == "" {
			continue
		}
		lower := strings.ToLower(key)
		for _, marker := range credentialQueryKeys {
			if strings.Contains(lower, marker) {
				pairs[i] = key + "=REDACTED"
				break
			}
		}
	}
	return raw[:q+1] + strings.Join(pairs, "&") + fragment
}

func stripJDBCPrefix(raw, prefix string) string {
	return strings.TrimPrefix(raw, prefix)
}

// stripAnyJDBCPrefix drops a leading "jdbc:" so the rest parses as scheme://host[:port]/path.
func stripAnyJDBCPrefix(raw string) string {
	return strings.TrimPrefix(raw, "jdbc:")
}

func optionalString(s string) *string {
	if s == "" {
		return nil
	}
	return &s
}

// kindAccent mirrors ConnectionDialog.vue's KIND_ACCENT so an import gets the rail color of a hand-made connection.
var kindAccent = map[string]string{
	"postgres":   "cyan",
	"mariadb":    "blue",
	"mysql":      "teal",
	"sqlite":     "violet",
	"clickhouse": "orange",
	"mongodb":    "green",
	"redis":      "red",
}

// truncateName caps the name at 120 UTF-16 units, because Input.Validate rejects longer names; the importer warns about the truncation.
func truncateName(name string) (out string, truncated bool) {
	return model.TruncateUTF16(name, 120)
}
