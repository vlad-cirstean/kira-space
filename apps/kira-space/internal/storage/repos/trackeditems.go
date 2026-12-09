package repos

import (
	"database/sql"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// AdeTrackedItemsRepo reads and writes `ade_tracked_items`; rows have no SQL foreign key, the
// update watcher deletes those of gone tasks or items.
type AdeTrackedItemsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

func scanTrackedItem(rows *sql.Rows) (model.AdeTrackedItem, bool, error) {
	var it model.AdeTrackedItem
	err := rows.Scan(&it.TaskID, &it.ItemKey, &it.Kind, &it.SeenJSON, &it.CurrentJSON, &it.SeenAt, &it.ObservedAt, &it.ChangedAt)
	return it, true, err
}

// List returns every tracked item.
func (r *AdeTrackedItemsRepo) List() ([]model.AdeTrackedItem, error) {
	return listTrackedItems(r.DB, r.Dialect)
}

func listTrackedItems(q sqlb.Querier, d sqlb.Dialect) ([]model.AdeTrackedItem, error) {
	c := kiraschema.AdeTrackedItems
	sb := d.Select(c.TaskID, c.ItemKey, c.Kind, c.SeenJSON, c.CurrentJSON, c.SeenAt, c.ObservedAt, c.ChangedAt).From(c.Table).
		OrderBy(c.TaskID, c.ItemKey)
	rows, err := sqlb.Query(q, sb)
	out, err := sqlitex.QueryAll(rows, err, scanTrackedItem)
	if err != nil {
		return nil, fmt.Errorf("repos: list tracked items: %w", err)
	}
	return out, nil
}

// Observe stores one pass in one transaction. merge sees each item's stored row (had is false for a
// new item) and returns the row to write, or false to leave it; reading the row inside the
// transaction keeps a concurrent MarkSeen from being overwritten. It reports whether anything
// changed.
func (r *AdeTrackedItemsRepo) Observe(
	obs []model.AdeTrackedObservation, deletes []model.AdeTrackedKey,
	merge func(old model.AdeTrackedItem, had bool, o model.AdeTrackedObservation) (model.AdeTrackedItem, bool),
) (bool, error) {
	if len(obs) == 0 && len(deletes) == 0 {
		return false, nil
	}
	tx, err := r.DB.Begin()
	if err != nil {
		return false, fmt.Errorf("repos: begin observe tracked items: %w", err)
	}
	defer tx.Rollback() //nolint:errcheck
	stored, err := listTrackedItems(tx, r.Dialect)
	if err != nil {
		return false, err
	}
	byKey := make(map[model.AdeTrackedKey]model.AdeTrackedItem, len(stored))
	for _, it := range stored {
		byKey[model.AdeTrackedKey{TaskID: it.TaskID, ItemKey: it.ItemKey}] = it
	}
	c := kiraschema.AdeTrackedItems
	changed := false
	for _, o := range obs {
		old, had := byKey[model.AdeTrackedKey{TaskID: o.TaskID, ItemKey: o.ItemKey}]
		it, write := merge(old, had, o)
		if !write {
			continue
		}
		ib := r.Dialect.InsertInto(c.Table).Cols(c.TaskID, c.ItemKey, c.Kind, c.SeenJSON, c.CurrentJSON, c.SeenAt, c.ObservedAt, c.ChangedAt).
			Values(it.TaskID, it.ItemKey, it.Kind, it.SeenJSON, it.CurrentJSON, it.SeenAt, it.ObservedAt, it.ChangedAt)
		sqlb.Upsert(ib, []string{c.TaskID, c.ItemKey}, []string{c.Kind, c.SeenJSON, c.CurrentJSON, c.SeenAt, c.ObservedAt, c.ChangedAt}, "")
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return false, fmt.Errorf("repos: upsert tracked item %s %s: %w", it.TaskID, it.ItemKey, err)
		}
		changed = true
	}
	for _, k := range deletes {
		del := r.Dialect.DeleteFrom(c.Table)
		del.Where(del.Equal(c.TaskID, k.TaskID), del.Equal(c.ItemKey, k.ItemKey))
		if _, err := sqlb.Exec(tx, del); err != nil {
			return false, fmt.Errorf("repos: delete tracked item %s %s: %w", k.TaskID, k.ItemKey, err)
		}
		changed = true
	}
	if err := tx.Commit(); err != nil {
		return false, fmt.Errorf("repos: commit observe tracked items: %w", err)
	}
	return changed, nil
}

// MarkSeen copies current to seen on the task's items, or on itemKeys, reporting whether any
// changed. Items observed after observedAt were never shown to the user and stay unseen.
func (r *AdeTrackedItemsRepo) MarkSeen(taskID string, itemKeys []string, observedAt, now int64) (bool, error) {
	c := kiraschema.AdeTrackedItems
	ub := r.Dialect.Update(c.Table)
	ub.Set(c.SeenJSON+" = "+c.CurrentJSON, ub.Assign(c.SeenAt, now), ub.Assign(c.ChangedAt, 0))
	where := []string{ub.Equal(c.TaskID, taskID), c.SeenJSON + " <> " + c.CurrentJSON, ub.LessEqualThan(c.ObservedAt, observedAt)}
	if len(itemKeys) > 0 {
		where = append(where, ub.In(c.ItemKey, sqlb.Args(itemKeys)...))
	}
	ub.Where(where...)
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return false, fmt.Errorf("repos: mark tracked items seen for %s: %w", taskID, err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return false, fmt.Errorf("repos: mark tracked items seen for %s: %w", taskID, err)
	}
	return n > 0, nil
}
