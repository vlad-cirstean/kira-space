package repos

import (
	"database/sql"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appstorage"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// WindowsRepo reads and writes the `windows` table: one row per workbench open now or at last quit.
type WindowsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

func (r *WindowsRepo) shared() *appstorage.WindowRepo {
	return &appstorage.WindowRepo{DB: r.DB, Dialect: r.Dialect}
}

// Used by windowsvc.Service's bound Ensure, the one call the renderer already makes before it asks
// for anything window-scoped.
func (r *WindowsRepo) GetMode(key string) (string, error) {
	return r.shared().GetMode(key, model.WindowModes)
}

// SetMode persists one window's module mode, delegating to appstorage.WindowRepo.SetMode, written
// on shutdown or mode-debounce.
func (r *WindowsRepo) SetMode(key string, mode string) error {
	return r.shared().SetMode(key, mode, model.WindowModes)
}

// ListAll is List plus the review windows, which only a restarted backend opens again.
func (r *WindowsRepo) ListAll() ([]model.WindowRecord, error) { return r.shared().List() }

// List returns every restorable window record in `order` (review windows excluded); read once at
// startup, so unprepared.
func (r *WindowsRepo) List() ([]model.WindowRecord, error) {
	all, err := r.shared().List()
	if err != nil {
		return nil, err
	}
	rows, err := sqlb.Query(r.DB, r.Dialect.Select(kiraschema.AdeReviewWindows.WindowKey).From(kiraschema.AdeReviewWindows.Table))
	review, err := sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (string, bool, error) {
		var k string
		err := rows.Scan(&k)
		return k, true, err
	})
	if err != nil {
		return nil, fmt.Errorf("repos: list review window keys: %w", err)
	}
	if len(review) == 0 {
		return all, nil
	}
	skip := make(map[string]bool, len(review))
	for _, k := range review {
		skip[k] = true
	}
	out := all[:0:0]
	for _, w := range all {
		if !skip[w.Key] {
			out = append(out, w)
		}
	}
	return out, nil
}

// Exists reports whether key names a live `windows` row.
func (r *WindowsRepo) Exists(key string) (bool, error) {
	return r.shared().Exists(key)
}

// Create inserts a new window record; the caller mints the key (a UUID the shell owns).
func (r *WindowsRepo) Create(rec model.WindowRecord) error {
	if err := rec.Validate(); err != nil {
		return fmt.Errorf("repos: %w", err)
	}
	return r.shared().Create(rec)
}

// Runs in one transaction so concurrent Ensure calls for a new key cannot both race the INSERT.
func (r *WindowsRepo) EnsureExists(key string) error {
	return r.shared().EnsureExists(key)
}

// SetBounds persists one window's rectangle.
func (r *WindowsRepo) SetBounds(key string, b model.WindowBounds) error {
	return r.shared().SetBounds(key, b)
}

// Delete removes one window's row; ON DELETE CASCADE removes its tabs too, whoever issues the
// DELETE.
func (r *WindowsRepo) Delete(key string) error {
	return r.shared().Delete(key)
}
