package hosts

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

var (
	ErrNotFound  = errors.New("hosts: host not found")
	ErrNameTaken = errors.New("hosts: a host with this name exists")
	// ErrInUse means tasks still point at the host (ade_tasks.host_id is RESTRICT).
	ErrInUse = errors.New("hosts: host has tasks")
)

// Store reads and writes the hosts table.
type Store struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

func imageJSON(s ImageSpec) (string, error) {
	b, err := json.Marshal(s)
	return string(b), err
}

// Create validates and inserts h, minting its id and timestamps.
func (s *Store) Create(h Host) (Host, error) {
	if err := h.Check(); err != nil {
		return Host{}, err
	}
	img, err := imageJSON(h.Image)
	if err != nil {
		return Host{}, err
	}
	h.ID = ids.NewID()
	h.CreatedAt = kiratime.NowMs()
	h.UpdatedAt = h.CreatedAt
	t := kiraschema.Hosts
	ib := s.Dialect.InsertInto(t.Table).Cols(t.ID, t.Name, t.Kind, t.Image, t.SeedDepth, t.CreatedAt, t.UpdatedAt).
		Values(h.ID, h.Name, h.Kind, img, h.SeedDepth, h.CreatedAt, h.UpdatedAt)
	if _, err := sqlb.Exec(s.DB, ib); err != nil {
		return Host{}, uniqueOr(err, fmt.Errorf("hosts: insert: %w", err))
	}
	return h, nil
}

func uniqueOr(err, other error) error {
	if strings.Contains(err.Error(), "UNIQUE constraint failed") {
		return ErrNameTaken
	}
	return other
}

// Update replaces name, image and seed depth. Kind never changes.
func (s *Store) Update(h Host) (Host, error) {
	if err := h.Check(); err != nil {
		return Host{}, err
	}
	img, err := imageJSON(h.Image)
	if err != nil {
		return Host{}, err
	}
	t := kiraschema.Hosts
	ub := s.Dialect.Update(t.Table)
	ub.Set(ub.Assign(t.Name, h.Name), ub.Assign(t.Image, img), ub.Assign(t.SeedDepth, h.SeedDepth), ub.Assign(t.UpdatedAt, kiratime.NowMs())).
		Where(ub.Equal(t.ID, h.ID))
	res, err := sqlb.Exec(s.DB, ub)
	if err != nil {
		return Host{}, uniqueOr(err, fmt.Errorf("hosts: update %s: %w", h.ID, err))
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return Host{}, ErrNotFound
	}
	return s.Get(h.ID)
}

var hostCols = []string{kiraschema.Hosts.ID, kiraschema.Hosts.Name, kiraschema.Hosts.Kind, kiraschema.Hosts.Image,
	kiraschema.Hosts.SeedDepth, kiraschema.Hosts.CreatedAt, kiraschema.Hosts.UpdatedAt}

type rowScanner interface{ Scan(dest ...any) error }

func scanHost(r rowScanner) (Host, error) {
	var h Host
	var img string
	var depth sql.NullInt64
	if err := r.Scan(&h.ID, &h.Name, &h.Kind, &img, &depth, &h.CreatedAt, &h.UpdatedAt); err != nil {
		return Host{}, err
	}
	if err := json.Unmarshal([]byte(img), &h.Image); err != nil {
		return Host{}, fmt.Errorf("hosts: host %s image: %w", h.ID, err)
	}
	if depth.Valid {
		d := int(depth.Int64)
		h.SeedDepth = &d
	}
	return h, nil
}

// Get returns one host, or ErrNotFound.
func (s *Store) Get(id string) (Host, error) {
	t := kiraschema.Hosts
	sb := s.Dialect.Select(hostCols...).From(t.Table)
	sb.Where(sb.Equal(t.ID, id))
	h, err := scanHost(sqlb.QueryRow(s.DB, sb))
	if errors.Is(err, sql.ErrNoRows) {
		return Host{}, ErrNotFound
	}
	return h, err
}

// List returns every host ordered by name.
func (s *Store) List() ([]Host, error) {
	t := kiraschema.Hosts
	sb := s.Dialect.Select(hostCols...).From(t.Table).OrderBy(t.Name)
	rows, err := sqlb.Query(s.DB, sb)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Host
	for rows.Next() {
		h, err := scanHost(rows)
		if err != nil {
			return nil, err
		}
		out = append(out, h)
	}
	return out, rows.Err()
}

// Delete removes a host row. Tasks that still point at it refuse with ErrInUse.
func (s *Store) Delete(id string) error {
	t := kiraschema.Hosts
	db := s.Dialect.DeleteFrom(t.Table)
	db.Where(db.Equal(t.ID, id))
	res, err := sqlb.Exec(s.DB, db)
	if err != nil {
		if strings.Contains(err.Error(), "FOREIGN KEY constraint failed") {
			return ErrInUse
		}
		return fmt.Errorf("hosts: delete %s: %w", id, err)
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return ErrNotFound
	}
	return nil
}

// TaskCount is how many tasks, archived ones too, run in the host.
func (s *Store) TaskCount(id string) (int, error) {
	t := kiraschema.AdeTasks
	sb := s.Dialect.Select("COUNT(*)").From(t.Table)
	sb.Where(sb.Equal(t.HostID, id))
	var n int
	err := sqlb.QueryRow(s.DB, sb).Scan(&n)
	return n, err
}
