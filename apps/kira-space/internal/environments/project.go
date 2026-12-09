package environments

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

const (
	folderName = "environments"
	// historyLimit bounds the prior values kept per variable.
	historyLimit = 20
)

// projection is a configfs.Projection: keeps the last good JSON and writes each file's rows in one
// transaction.
type projection struct{ s *Store }

func (p *projection) Snapshot() (map[string]string, error) {
	return configfs.TableProjection{DB: p.s.o.DB, Folder: folderName}.Snapshot()
}

func (p *projection) Record(file, valueJSON string, now int64) error {
	stem, ok := StemOf(file, FileExt)
	if !ok {
		return nil
	}
	return p.s.tx(func(tx *sql.Tx, ch *Changes) error {
		c := kiraschema.ConfigLastValid
		ib := p.s.o.Dialect.InsertInto(c.Table).Cols(c.Folder, c.File, c.ValueJSON, c.RecordedAt).Values(folderName, file, valueJSON, now)
		sqlb.Upsert(ib, []string{c.Folder, c.File}, []string{c.ValueJSON, c.RecordedAt}, "")
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return fmt.Errorf("environments: record last valid %s: %w", file, err)
		}
		return p.s.record(tx, stem, valueJSON, ch)
	})
}

func (p *projection) Forget(file string) error {
	return p.s.tx(func(tx *sql.Tx, ch *Changes) error {
		c := kiraschema.ConfigLastValid
		del := p.s.o.Dialect.DeleteFrom(c.Table)
		del.Where(del.Equal(c.Folder, folderName), del.Equal(c.File, file))
		if _, err := sqlb.Exec(tx, del); err != nil {
			return fmt.Errorf("environments: forget last valid %s: %w", file, err)
		}
		if stem, ok := StemOf(file, FileExt); ok {
			return p.s.forget(tx, stem, ch)
		}
		return nil
	})
}

// tx runs fn in a transaction and, on commit, adds its reported changes to the pending set.
func (s *Store) tx(fn func(tx *sql.Tx, ch *Changes) error) error {
	tx, err := s.o.DB.Begin()
	if err != nil {
		return fmt.Errorf("environments: begin: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	var ch Changes
	if err := fn(tx, &ch); err != nil {
		return err
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("environments: commit: %w", err)
	}
	s.pend.merge(ch)
	return nil
}

func (s *Store) record(tx *sql.Tx, stem, valueJSON string, ch *Changes) error {
	var f File
	if err := json.Unmarshal([]byte(valueJSON), &f); err != nil {
		return fmt.Errorf("environments: decode %s: %w", stem, err)
	}
	color := normalColor(f.Color)
	now := kiratime.NowMs()
	d := s.o.Dialect
	c := kiraschema.Environments
	var id, name, description, oldColor string
	sel := d.Select(c.ID, c.Name, c.Description, c.Color).From(c.Table)
	sel.Where(sel.Equal(c.Stem, stem))
	err := sqlb.QueryRow(tx, sel).Scan(&id, &name, &description, &oldColor)
	switch {
	case errors.Is(err, sql.ErrNoRows):
		id = ids.NewID()
		order, err := sqlb.NextSortOrder(tx, d, c.Table, c.SortOrder, nil)
		if err != nil {
			return err
		}
		ib := d.InsertInto(c.Table).Cols(c.ID, c.Name, c.SortOrder, c.IsActive, c.Description, c.Color, c.CreatedAt, c.UpdatedAt, c.Stem).
			Values(id, f.Name, order, 0, f.Description, color, now, now, stem)
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return fmt.Errorf("environments: insert environment %s: %w", stem, err)
		}
		ch.List = true
	case err != nil:
		return fmt.Errorf("environments: read environment %s: %w", stem, err)
	case name != f.Name || description != f.Description || oldColor != color:
		ub := d.Update(c.Table)
		ub.Set(ub.Assign(c.Name, f.Name), ub.Assign(c.Description, f.Description), ub.Assign(c.Color, color), ub.Assign(c.UpdatedAt, now)).
			Where(ub.Equal(c.ID, id))
		if _, err := sqlb.Exec(tx, ub); err != nil {
			return fmt.Errorf("environments: update environment %s: %w", stem, err)
		}
		ch.List = true
	}
	changed, err := SyncVariables(tx, d, EnvironmentTable, id, f.Variables)
	if changed {
		ch.variables(id)
	}
	return err
}

func (s *Store) forget(tx *sql.Tx, stem string, ch *Changes) error {
	d := s.o.Dialect
	c := kiraschema.Environments
	var id string
	sel := d.Select(c.ID).From(c.Table)
	sel.Where(sel.Equal(c.Stem, stem))
	err := sqlb.QueryRow(tx, sel).Scan(&id)
	if errors.Is(err, sql.ErrNoRows) {
		return nil
	}
	if err != nil {
		return fmt.Errorf("environments: read environment %s: %w", stem, err)
	}
	del := d.DeleteFrom(c.Table)
	del.Where(del.Equal(c.ID, id))
	if _, err := sqlb.Exec(tx, del); err != nil {
		return fmt.Errorf("environments: delete environment %s: %w", stem, err)
	}
	ch.List = true
	ch.variables(id)
	return s.reindex(tx)
}

// VariableTable names the columns of one variable table and its history table; the collection
// and environment tables share a shape, so one sync serves both.
type VariableTable struct {
	Table, ID, Owner, Name, Value, IsSecret, SortOrder, Description, SecretRef, CreatedAt, UpdatedAt string
	History, HistID, HistVariableID, HistValue, HistIsSecret, HistSecretValue, HistRecordedAt        string
}

// EnvironmentTable is the environment variable table.
var EnvironmentTable = func() VariableTable {
	c, h := kiraschema.EnvironmentVariables, kiraschema.EnvironmentVariableHistory
	return VariableTable{c.Table, c.ID, c.EnvironmentID, c.Name, c.Value, c.IsSecret, c.SortOrder, c.Description, c.SecretRef, c.CreatedAt, c.UpdatedAt,
		h.Table, h.ID, h.VariableID, h.Value, h.IsSecret, h.SecretValue, h.RecordedAt}
}()

// CollectionTable is the collection variable table.
var CollectionTable = func() VariableTable {
	c, h := kiraschema.APIVariables, kiraschema.APIVariableHistory
	return VariableTable{c.Table, c.ID, c.CollectionID, c.Name, c.Value, c.IsSecret, c.SortOrder, c.Description, c.SecretRef, c.CreatedAt, c.UpdatedAt,
		h.Table, h.ID, h.VariableID, h.Value, h.IsSecret, h.SecretValue, h.RecordedAt}
}()

type varRow struct {
	id, value, ref, description string
	secret                      bool
	order                       int
}

func boolInt(b bool) int {
	if b {
		return 1
	}
	return 0
}

// SyncVariables makes the owner's rows match vars: a changed plain value keeps its old one in
// history, a variable gone from the file loses its row. It reports whether any row changed.
func SyncVariables(tx *sql.Tx, d sqlb.Dialect, t VariableTable, ownerID string, vars []Variable) (bool, error) {
	existing, all, err := loadVariableRows(tx, d, t, ownerID)
	if err != nil {
		return false, err
	}
	kept := map[string]bool{}
	now := kiratime.NowMs()
	changed := false
	for i, v := range vars {
		secret := v.Secret != ""
		ref := SecretNameOf(v.Secret)
		value := v.Value
		if secret {
			value = ""
		}
		var refArg any
		if secret {
			refArg = ref
		}
		old, found := existing[v.Name]
		if !found {
			ib := d.InsertInto(t.Table).Cols(t.ID, t.Owner, t.Name, t.Value, t.IsSecret, t.SortOrder, t.Description, t.SecretRef, t.CreatedAt, t.UpdatedAt).
				Values(ids.NewID(), ownerID, v.Name, value, boolInt(secret), i, v.Description, refArg, now, now)
			if _, err := sqlb.Exec(tx, ib); err != nil {
				return false, fmt.Errorf("environments: insert variable: %w", err)
			}
			changed = true
			continue
		}
		kept[old.id] = true
		if old.secret == secret && old.value == value && old.ref == ref && old.description == v.Description && old.order == i {
			continue
		}
		if err := updateVariable(tx, d, t, old, v, value, secret, refArg, i, now); err != nil {
			return false, err
		}
		changed = true
	}
	for _, id := range all {
		if kept[id] {
			continue
		}
		del := d.DeleteFrom(t.Table)
		del.Where(del.Equal(t.ID, id))
		if _, err := sqlb.Exec(tx, del); err != nil {
			return false, fmt.Errorf("environments: delete variable: %w", err)
		}
		changed = true
	}
	return changed, nil
}

func loadVariableRows(tx *sql.Tx, d sqlb.Dialect, t VariableTable, ownerID string) (map[string]varRow, []string, error) {
	sel := d.Select(t.ID, t.Name, t.Value, t.IsSecret, "COALESCE("+t.SecretRef+", '')", t.Description, t.SortOrder).From(t.Table)
	sel.Where(sel.Equal(t.Owner, ownerID)).OrderBy(t.SortOrder, sqlb.RowID)
	rows, err := sqlb.Query(tx, sel)
	if err != nil {
		return nil, nil, fmt.Errorf("environments: read variables: %w", err)
	}
	defer rows.Close()
	existing := map[string]varRow{}
	var all []string
	for rows.Next() {
		var name string
		var r varRow
		var secret int
		if err := rows.Scan(&r.id, &name, &r.value, &secret, &r.ref, &r.description, &r.order); err != nil {
			return nil, nil, fmt.Errorf("environments: scan variable: %w", err)
		}
		r.secret = secret != 0
		all = append(all, r.id)
		if _, dup := existing[name]; !dup {
			existing[name] = r
		}
	}
	if err := rows.Err(); err != nil {
		return nil, nil, fmt.Errorf("environments: variables: %w", err)
	}
	return existing, all, nil
}

func updateVariable(tx *sql.Tx, d sqlb.Dialect, t VariableTable, old varRow, v Variable, value string, secret bool, refArg any, order int, now int64) error {
	if !old.secret && !secret && old.value != value {
		if err := recordHistory(tx, d, t, old.id, old.value, now); err != nil {
			return err
		}
	}
	if secret && !old.secret {
		del := d.DeleteFrom(t.History)
		del.Where(del.Equal(t.HistVariableID, old.id), del.Equal(t.HistIsSecret, 0))
		if _, err := sqlb.Exec(tx, del); err != nil {
			return fmt.Errorf("environments: purge plain history: %w", err)
		}
	}
	ub := d.Update(t.Table)
	ub.Set(ub.Assign(t.Value, value), ub.Assign(t.IsSecret, boolInt(secret)), ub.Assign(t.SecretRef, refArg),
		ub.Assign(t.Description, v.Description), ub.Assign(t.SortOrder, order), ub.Assign(t.UpdatedAt, now)).
		Where(ub.Equal(t.ID, old.id))
	if _, err := sqlb.Exec(tx, ub); err != nil {
		return fmt.Errorf("environments: update variable: %w", err)
	}
	return nil
}

func recordHistory(tx *sql.Tx, d sqlb.Dialect, t VariableTable, variableID, old string, now int64) error {
	ib := d.InsertInto(t.History).Cols(t.HistID, t.HistVariableID, t.HistValue, t.HistIsSecret, t.HistSecretValue, t.HistRecordedAt).
		Values(ids.NewID(), variableID, old, 0, nil, now)
	if _, err := sqlb.Exec(tx, ib); err != nil {
		return fmt.Errorf("environments: insert history: %w", err)
	}
	keep := d.Select(t.HistID).From(t.History)
	keep.Where(keep.Equal(t.HistVariableID, variableID)).OrderBy(t.HistRecordedAt+" DESC", sqlb.RowID+" DESC").Limit(historyLimit)
	del := d.DeleteFrom(t.History)
	del.Where(del.Equal(t.HistVariableID, variableID), del.NotIn(t.HistID, keep))
	if _, err := sqlb.Exec(tx, del); err != nil {
		return fmt.Errorf("environments: trim history: %w", err)
	}
	return nil
}
