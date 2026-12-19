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
// change request watcher deletes those of gone tasks or items.
type AdeTrackedItemsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

func scanTrackedItem(rows *sql.Rows) (model.AdeTrackedItem, bool, error) {
	var it model.AdeTrackedItem
	err := rows.Scan(&it.TaskID, &it.ItemKey, &it.CurrentJSON)
	return it, true, err
}

// List returns every tracked item.
func (r *AdeTrackedItemsRepo) List() ([]model.AdeTrackedItem, error) {
	return listTrackedItems(r.DB, r.Dialect)
}

func listTrackedItems(q sqlb.Querier, d sqlb.Dialect) ([]model.AdeTrackedItem, error) {
	c := kiraschema.AdeTrackedItems
	sb := d.Select(c.TaskID, c.ItemKey, c.CurrentJSON).From(c.Table).
		OrderBy(c.TaskID, c.ItemKey)
	rows, err := sqlb.Query(q, sb)
	out, err := sqlitex.QueryAll(rows, err, scanTrackedItem)
	if err != nil {
		return nil, fmt.Errorf("repos: list tracked items: %w", err)
	}
	return out, nil
}

// Observe stores one pass in one transaction. merge sees each item's stored row (had is false for a
// new item) and returns the row to write, or false to leave it.
func (r *AdeTrackedItemsRepo) Observe(
	obs []model.AdeTrackedObservation, deletes []model.AdeTrackedKey,
	merge func(old model.AdeTrackedItem, had bool, o model.AdeTrackedObservation) (model.AdeTrackedItem, bool),
) error {
	if len(obs) == 0 && len(deletes) == 0 {
		return nil
	}
	tx, err := r.DB.Begin()
	if err != nil {
		return fmt.Errorf("repos: begin observe tracked items: %w", err)
	}
	defer tx.Rollback() //nolint:errcheck
	stored, err := listTrackedItems(tx, r.Dialect)
	if err != nil {
		return err
	}
	byKey := make(map[model.AdeTrackedKey]model.AdeTrackedItem, len(stored))
	for _, it := range stored {
		byKey[model.AdeTrackedKey{TaskID: it.TaskID, ItemKey: it.ItemKey}] = it
	}
	c := kiraschema.AdeTrackedItems
	for _, o := range obs {
		old, had := byKey[model.AdeTrackedKey{TaskID: o.TaskID, ItemKey: o.ItemKey}]
		it, write := merge(old, had, o)
		if !write {
			continue
		}
		ib := r.Dialect.InsertInto(c.Table).Cols(c.TaskID, c.ItemKey, c.CurrentJSON).Values(it.TaskID, it.ItemKey, it.CurrentJSON)
		sqlb.Upsert(ib, []string{c.TaskID, c.ItemKey}, []string{c.CurrentJSON}, "")
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return fmt.Errorf("repos: upsert tracked item %s %s: %w", it.TaskID, it.ItemKey, err)
		}
	}
	for _, k := range deletes {
		del := r.Dialect.DeleteFrom(c.Table)
		del.Where(del.Equal(c.TaskID, k.TaskID), del.Equal(c.ItemKey, k.ItemKey))
		if _, err := sqlb.Exec(tx, del); err != nil {
			return fmt.Errorf("repos: delete tracked item %s %s: %w", k.TaskID, k.ItemKey, err)
		}
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("repos: commit observe tracked items: %w", err)
	}
	return nil
}
