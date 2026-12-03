package sqlite

import (
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// busyTimeoutMS is client.ts's BUSY_TIMEOUT_MS — node:sqlite's own default is 0 (fail immediately
// on a lock); 5s matches storage/db.ts's own `PRAGMA busy_timeout` for Kira's app database.
const busyTimeoutMS = "5000"

// resolveFilePath is client.ts's. Go's net/url.Parse already percent-decodes Path (JS's URL.pathname does
// not), so no second url.PathUnescape: it would double-decode a literal "%".
func resolveFilePath(cfg model.ResolvedConnectionConfig) (string, error) {
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		u, err := url.Parse(*cfg.URI)
		if err != nil {
			return "", adapters.T(adapters.CodeConnect, "backend.studio.adapter.uriParseFailed.body", nil, err)
		}
		path := strings.TrimPrefix(u.Path, "/")
		if path == "" {
			return "", adapters.T(adapters.CodeConnect, "backend.studio.adapter.uriParseFailed.body", nil, nil)
		}
		if err := rejectDSNMetacharacters(path); err != nil {
			return "", err
		}
		return path, nil
	}
	path := ""
	if cfg.Database != nil {
		path = strings.TrimSpace(*cfg.Database)
	}
	if path == "" {
		return "", adapters.T(adapters.CodeConnect, "backend.studio.adapter.databaseFileMissing.body", nil, nil)
	}
	if err := rejectDSNMetacharacters(path); err != nil {
		return "", err
	}
	return path, nil
}

// rejectDSNMetacharacters: buildDSN builds "file:" + path + "?" + query, and SQLite's URI parser splits at
// the first `?` and `#`, so a path like `/data/x.db?mode=rwc&_query_only=0` would defeat read-only.
// Rejected, not encoded; `%` too (percent-decoded).
func rejectDSNMetacharacters(path string) error {
	if strings.ContainsAny(path, "?#%") {
		return adapters.T(adapters.CodeConnect, "backend.studio.adapter.databasePathCharacters.body", nil, nil)
	}
	return nil
}

// assertFileExists: Kira never creates a database. A plain DSN open silently creates an empty file (see
// buildDSN), so check first and fail a typo as E_NOT_FOUND.
func assertFileExists(path string) error {
	info, err := fileservice.Host().Stat(path)
	if err != nil {
		return adapters.New(adapters.CodeNotFound, "no database file at \""+path+"\"", nil)
	}
	if !info.Mode.IsRegular() {
		return adapters.New(adapters.CodeConnect, "\""+path+"\" is not a regular file", nil)
	}
	return nil
}

// buildDSN passes every option through the modernc DSN query string. `mode=ro`/`mode=rw`, never `rwc`: a
// missing file fails SQLITE_CANTOPEN and creates nothing (verified). assertFileExists is the primary
// defence; this is the second line.
func buildDSN(path string, readOnly bool) string {
	q := url.Values{}
	q.Set("_busy_timeout", busyTimeoutMS)
	q.Set("_foreign_keys", "1")
	q.Set("_txlock", "immediate")
	if readOnly {
		q.Set("_query_only", "1")
		q.Set("mode", "ro")
	} else {
		q.Set("mode", "rw")
	}
	return "file:" + path + "?" + q.Encode()
}
