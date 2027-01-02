package maskrules

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/kiratime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// A rule written (cache invalidated) between MaskSetFor's query and store must not leave the
// pre-write set cached.
func TestMaskSetForDoesNotCacheSetStaleAfterConcurrentWrite(t *testing.T) {
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	db, err := datastore.Open(config.KiraSpaceHome())
	if err != nil {
		t.Fatalf("datastore.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	r := repos.NewBlockRepos(db, nil)
	now := kiratime.NowMs()
	if _, err := db.Exec(
		`INSERT INTO connections (id, name, kind, color, mode, read_only, created_at, updated_at, sort_order)
		 VALUES ('c1', 'c1', 'postgres', 'blue', 'fields', 0, ?, ?, 0)`, now, now,
	); err != nil {
		t.Fatalf("seed connection: %v", err)
	}

	svc := New(r.MaskRules, nil, nil)
	svc.afterRead = func() {
		svc.afterRead = nil
		// A file load projects the rule row, then invalidates the cache.
		if _, err := db.Exec(
			`INSERT INTO connection_mask_rules (id, connection_id, table_name, column_name, mask_kind, keep_hint, correlate, created_at, updated_at)
			 VALUES ('r1', 'c1', '*', 'email', 'redact', 0, 0, ?, ?)`, now, now,
		); err != nil {
			t.Errorf("insert rule: %v", err)
		}
		svc.Invalidate("c1")
	}
	if _, err := svc.MaskSetFor("c1"); err != nil {
		t.Fatalf("MaskSetFor: %v", err)
	}
	set, err := svc.MaskSetFor("c1")
	if err != nil {
		t.Fatalf("MaskSetFor: %v", err)
	}
	if _, ok := set.Rules["email"]; !ok {
		t.Fatal("second MaskSetFor served the stale pre-write set")
	}
}
