package sqlite

import (
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// busyTimeoutMS: the driver's default 0 fails at once on a lock; 5s matches Kira's app database
// PRAGMA.
const busyTimeoutMS = "5000"

// resolveFilePath: url.Parse already percent-decodes Path; a second PathUnescape would
// double-decode "%".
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

// rejectDSNMetacharacters: SQLite's URI parser splits at the first `?` and `#`, defeating
// read-only; rejected, as is `%`.
func rejectDSNMetacharacters(path string) error {
	if strings.ContainsAny(path, "?#%") {
		return adapters.T(adapters.CodeConnect, "backend.studio.adapter.databasePathCharacters.body", nil, nil)
	}
	return nil
}

// assertFileExists: Kira never creates a database; a plain DSN open would (see buildDSN), so a typo
// fails E_NOT_FOUND.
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

// buildDSN uses mode=ro/rw, never rwc: a missing file fails SQLITE_CANTOPEN; assertFileExists is
// the first defence.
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
