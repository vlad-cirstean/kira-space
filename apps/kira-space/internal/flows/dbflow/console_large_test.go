package dbflow

import (
	"errors"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// backend half: a console result is bounded (rows, bytes, cell bytes) and a slow data op never
// blocks the session; tests/ui/studio/console-large-result.spec.ts mirrors it.

// 12,000 rows of one 80,000-char cell: past the row cap and MaxCellBytes, so the byte budget stops
// the page.
func TestConsoleLargeResultCapped(t *testing.T) {
	app, conn, _ := sqliteApp(t, "large", "create table seed (id integer)")
	ds := app.DataStream(t)

	pages, err := ds.Execute(conn.ID, "", `with recursive n(i) as (select 1 union all select i + 1 from n where i < 12000)
select i, hex(zeroblob(40000)) as body from n`)
	if err != nil || len(pages) != 1 {
		t.Fatalf("Execute = %d pages, %v", len(pages), err)
	}
	p := pages[0]
	if !p.PosTruncated {
		t.Fatalf("page of %d rows is not reported truncated", p.RowCount)
	}
	if p.RowCount == 0 || p.RowCount > consoleCapRows || p.RowCount >= 12000 {
		t.Fatalf("RowCount = %d, want 0 < rows < 12000 and <= %d", p.RowCount, consoleCapRows)
	}
	t.Logf("capped page: %d rows", p.RowCount)
	total := 0
	for i, row := range p.Rows {
		body, _ := row[1].(string)
		if len(body) > maxCellBytes {
			t.Fatalf("row %d cell is %d bytes, want <= %d", i, len(body), maxCellBytes)
		}
		if !p.Truncated[i] {
			t.Fatalf("row %d: an 80,000-char cell is not flagged truncated", i)
		}
		total += len(body)
	}
	if total > consoleCapBytes {
		t.Fatalf("page holds %d cell bytes, want <= %d", total, consoleCapBytes)
	}
}

// A slow statement runs on its own op: a second connection's read still answers, Cancel reaches it,
// the execute ends E_CANCELLED.
func TestConsoleSlowQueryResponsiveAndCancellable(t *testing.T) {
	app := wireapp.New(t)
	path := filepath.Join(t.TempDir(), "slow.db")
	sqliteExec(t, path, "create table items (id integer primary key, label text)", "insert into items (label) values ('a'), ('b')")
	slow := createConn(t, app, sqliteInput("slow", path))
	other := createConn(t, app, sqliteInput("other", path))
	connect(t, app, slow.ID)
	connect(t, app, other.ID)
	ds := app.DataStream(t)

	opID, wait := ds.ExecuteFire(slow.ID, "", `with recursive c(x) as (select 1 union all select x + 1 from c where x < 1000000000) select count(*) from c`)

	read := make(chan error, 1)
	go func() {
		_, _, err := ds.Read(wirestream.ReadArgs{ConnectionID: other.ID, Path: tableNodePath(t, app, other.ID, "items"), PageSize: 10})
		read <- err
	}()
	select {
	case err := <-read:
		if err != nil {
			t.Fatalf("Read beside a running statement: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("Read did not answer within 5s while a statement ran")
	}

	// The fire is async: Cancel before the op registers answers false, remembering the cancel.
	deadline := time.Now().Add(5 * time.Second)
	for !opRunning(t, app, opID) {
		if time.Now().After(deadline) {
			t.Fatal("slow statement never registered as a running op within 5s")
		}
		time.Sleep(5 * time.Millisecond)
	}
	if res, err := app.Test.CancelOperation(ctx, testseam.CancelOperationArgs{OpID: opID}); err != nil || !res.Found {
		t.Fatalf("Cancel(%s) = %v, %v", opID, res.Found, err)
	}
	done := make(chan error, 1)
	go func() { _, err := wait(); done <- err }()
	select {
	case err := <-done:
		var derr *wirestream.DataError
		if !errors.As(err, &derr) || derr.Code != "E_CANCELLED" {
			t.Fatalf("cancelled execute: err = %v, want E_CANCELLED", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("cancelled execute did not end within 5s")
	}
}
