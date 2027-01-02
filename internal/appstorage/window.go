// Package appstorage holds what the app's stores share: the `windows` table and its geometry.
package appstorage

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// WindowBounds is a plain screen rectangle shared by every app's stored geometry; internal/shell
// aliases it and apps convert their model type at their boundary.
type WindowBounds struct {
	X      float64 `json:"x"`
	Y      float64 `json:"y"`
	Width  float64 `json:"width"`
	Height float64 `json:"height"`
}

// ValidateWindowBounds checks the identity envelope every app's WindowRecord.Validate enforces
// before a write: key non-empty, order >= 0.
func ValidateWindowBounds(key string, order int) error {
	if key == "" {
		return errors.New("model: window: key is required")
	}
	if order < 0 {
		return fmt.Errorf("model: window %q: order must be >= 0", key)
	}
	return nil
}

// WindowRecord is a `windows` row's identity and geometry minus `mode` (per app model), so List and
// Delete live here, GetMode and SetMode per app.
type WindowRecord struct {
	Key    string        `json:"key"`
	Order  int           `json:"order"`
	Bounds *WindowBounds `json:"bounds"`
}

func (w WindowRecord) Validate() error {
	return ValidateWindowBounds(w.Key, w.Order)
}

// WindowRepo reads and writes the `windows` identity and geometry columns.
type WindowRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

// Create inserts rec without `mode`: the column falls back to the migration DEFAULT.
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

// List returns window records in `order` minus `mode`; Kira Space's WindowsRepo.List delegates
// here, Studio reads its extra `mode` in the same query.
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

// Delete removes one window's row; the DB's ON DELETE CASCADE (tabs.window_key) fires whichever Go
// code issues it.
func (r *WindowRepo) Delete(key string) error {
	c := kiraschema.Windows
	db := r.Dialect.DeleteFrom(c.Table)
	db.Where(db.Equal(c.Key, key))
	if _, err := sqlb.Exec(r.DB, db); err != nil {
		return fmt.Errorf("appstorage/windows: delete %s: %w", key, err)
	}
	return nil
}
