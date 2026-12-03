package appstorage

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// WindowBounds is a plain screen rectangle shared by every window's stored geometry; internal/shell aliases it and apps convert
// their storage/model.WindowBounds at their own boundary, so this package imports no per-app storage.
type WindowBounds struct {
	X      float64 `json:"x"`
	Y      float64 `json:"y"`
	Width  float64 `json:"width"`
	Height float64 `json:"height"`
}

// ValidateWindowBounds checks the identity envelope every app's WindowRecord.Validate enforces before a write: key non-empty,
// order >= 0, whatever extra fields the app's record carries.
func ValidateWindowBounds(key string, order int) error {
	if key == "" {
		return errors.New("model: window: key is required")
	}
	if order < 0 {
		return fmt.Errorf("model: window %q: order must be >= 0", key)
	}
	return nil
}

// WindowRecord is one row of the `windows` table's identity and geometry columns, minus `mode`: each app's storage/model.WindowRecord
// carries Mode itself, so List and Delete live here while GetMode and SetMode stay per-app. internal/shell's WindowRecord aliases this.
type WindowRecord struct {
	Key    string        `json:"key"`
	Order  int           `json:"order"`
	Bounds *WindowBounds `json:"bounds"`
}

// Validate is the same non-empty-identity envelope every app's own WindowRecord.Validate enforces.
func (w WindowRecord) Validate() error {
	return ValidateWindowBounds(w.Key, w.Order)
}

// WindowRepo reads and writes the `windows` table's identity/geometry columns, plus the shared,
// vocabulary-parametrised GetMode/SetMode below (both apps now carry a `mode` column).
type WindowRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

// Supplied by the caller (each app's own storage/model package) rather than owned here, so the
// vocabulary itself stays where each app's module registry does.
type WindowModes struct {
	Default string
	Valid   []string
}

// Normalize returns mode if it is in m.Valid, else m.Default: a hand-edited database or a value from a removed module must
// never fail a window open.
func (m WindowModes) Normalize(mode string) string {
	for _, v := range m.Valid {
		if v == mode {
			return mode
		}
	}
	return m.Default
}

// GetMode reads one window's stored mode, normalised against modes; windowsvc.Service's bound Ensure uses it, carrying `mode`
// to the frontend at boot without a second round trip.
func (r *WindowRepo) GetMode(key string, modes WindowModes) (string, error) {
	var mode string
	c := kiraschema.Windows
	sb := r.Dialect.Select(c.Mode).From(c.Table)
	sb.Where(sb.Equal(c.Key, key))
	err := sqlb.QueryRow(r.DB, sb).Scan(&mode)
	if errors.Is(err, sql.ErrNoRows) {
		return "", fmt.Errorf("appstorage/windows: %s: no such window", key)
	}
	if err != nil {
		return "", fmt.Errorf("appstorage/windows: get mode %s: %w", key, err)
	}
	return modes.Normalize(mode), nil
}

// SetMode persists one window's app mode — written on shutdown/mode-debounce rather than on every
// mode click (a mode switch itself schedules no write).
func (r *WindowRepo) SetMode(key, mode string, modes WindowModes) error {
	c := kiraschema.Windows
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.Mode, modes.Normalize(mode))).Where(ub.Equal(c.Key, key))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("appstorage/windows: update mode %s: %w", key, err)
	}
	if n, err := res.RowsAffected(); err == nil && n == 0 {
		return fmt.Errorf("appstorage/windows: %s: no such window", key)
	}
	return nil
}

// Exists reports whether key names a live `windows` row.
func (r *WindowRepo) Exists(key string) (bool, error) {
	var one int
	c := kiraschema.Windows
	sb := r.Dialect.Select("1").From(c.Table)
	sb.Where(sb.Equal(c.Key, key))
	err := sqlb.QueryRow(r.DB, sb).Scan(&one)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("appstorage/windows: exists %s: %w", key, err)
	}
	return true, nil
}

// Create inserts rec without `mode`: the apps' mode column falls back to the migration DEFAULT on insert and is set afterward
// by SetMode, so dropping it here changes nothing observable.
func (r *WindowRepo) Create(rec WindowRecord) error {
	if err := rec.Validate(); err != nil {
		return fmt.Errorf("appstorage/windows: %w", err)
	}
	var boundsJSON any
	if rec.Bounds != nil {
		encoded, err := json.Marshal(rec.Bounds)
		if err != nil {
			return fmt.Errorf("appstorage/windows: encode bounds: %w", err)
		}
		boundsJSON = string(encoded)
	}
	c := kiraschema.Windows
	ib := r.Dialect.InsertInto(c.Table).Cols(c.Key, c.SortOrder, c.BoundsJSON).Values(rec.Key, rec.Order, boundsJSON)
	if _, err := sqlb.Exec(r.DB, ib); err != nil {
		return fmt.Errorf("appstorage/windows: insert %s: %w", rec.Key, err)
	}
	return nil
}

// List returns every window record in `order`, minus `mode`; Kira Space's WindowsRepo.List delegates here, a Studio list reads
// its own extra `mode` column in the same query.
func (r *WindowRepo) List() ([]WindowRecord, error) {
	c := kiraschema.Windows
	sb := r.Dialect.Select(c.Key, c.SortOrder, c.BoundsJSON).From(c.Table).OrderBy(c.SortOrder + " ASC")
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, fmt.Errorf("appstorage/windows: query: %w", err)
	}
	defer rows.Close()

	out := []WindowRecord{}
	for rows.Next() {
		var (
			key        string
			order      int
			boundsJSON sql.NullString
		)
		if err := rows.Scan(&key, &order, &boundsJSON); err != nil {
			return nil, fmt.Errorf("appstorage/windows: scan: %w", err)
		}
		rec := WindowRecord{Key: key, Order: order}
		if boundsJSON.Valid && boundsJSON.String != "" {
			var b WindowBounds
			if err := json.Unmarshal([]byte(boundsJSON.String), &b); err == nil {
				rec.Bounds = &b
			}
		}
		out = append(out, rec)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("appstorage/windows: rows: %w", err)
	}
	return out, nil
}

// Delete removes one window's row; a DB-level ON DELETE CASCADE (tabs.window_key) fires whichever Go code issues it.
func (r *WindowRepo) Delete(key string) error {
	c := kiraschema.Windows
	db := r.Dialect.DeleteFrom(c.Table)
	db.Where(db.Equal(c.Key, key))
	if _, err := sqlb.Exec(r.DB, db); err != nil {
		return fmt.Errorf("appstorage/windows: delete %s: %w", key, err)
	}
	return nil
}

// Runs inside one transaction so two concurrent Ensure calls for the same brand-new key can't both
// observe "absent" and then race each other's INSERT.
func (r *WindowRepo) EnsureExists(key string) error {
	tx, err := r.DB.Begin()
	if err != nil {
		return fmt.Errorf("appstorage/windows: ensure begin: %w", err)
	}
	defer tx.Rollback() //nolint:errcheck

	c := kiraschema.Windows
	var exists bool
	probe := r.Dialect.Select("1").From(c.Table)
	probe.Where(probe.Equal(c.Key, key))
	check := r.Dialect.Select()
	check.Select(check.Exists(probe))
	if err := sqlb.QueryRow(tx, check).Scan(&exists); err != nil {
		return fmt.Errorf("appstorage/windows: ensure exists %s: %w", key, err)
	}
	if !exists {
		var maxOrder sql.NullInt64
		if err := sqlb.QueryRow(tx, r.Dialect.Select("MAX("+c.SortOrder+")").From(c.Table)).Scan(&maxOrder); err != nil {
			return fmt.Errorf("appstorage/windows: ensure max order: %w", err)
		}
		order := 0
		if maxOrder.Valid {
			order = int(maxOrder.Int64) + 1
		}
		ib := r.Dialect.InsertInto(c.Table).Cols(c.Key, c.SortOrder, c.BoundsJSON).Values(key, order, nil)
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return fmt.Errorf("appstorage/windows: ensure insert %s: %w", key, err)
		}
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("appstorage/windows: ensure commit: %w", err)
	}
	return nil
}

// SetBounds persists one window's rectangle.
func (r *WindowRepo) SetBounds(key string, b WindowBounds) error {
	encoded, err := json.Marshal(b)
	if err != nil {
		return fmt.Errorf("appstorage/windows: encode bounds: %w", err)
	}
	c := kiraschema.Windows
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.BoundsJSON, string(encoded))).Where(ub.Equal(c.Key, key))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("appstorage/windows: update %s: %w", key, err)
	}
	if n, err := res.RowsAffected(); err == nil && n == 0 {
		return fmt.Errorf("appstorage/windows: %s: no such window", key)
	}
	return nil
}
