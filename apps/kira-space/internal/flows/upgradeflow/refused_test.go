package upgradeflow_test

import (
	"bytes"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// Until the wire harness can expect a refused start, the Go store is opened as the app does it.
func TestUpgradeRefused(t *testing.T) {
	for _, version := range []int{999, 139} {
		t.Run(strconv.Itoa(version), func(t *testing.T) {
			h := staged(t, wireapp.New(t), "v0.3.40")
			file := filepath.Join(h.Space, "kira.db")
			db, err := sqlitex.Open(file)
			if err != nil {
				t.Fatal(err)
			}
			if _, err := db.Exec(`UPDATE schema_version SET version = ?`, version); err != nil {
				t.Fatal(err)
			}
			if err := db.Close(); err != nil {
				t.Fatal(err)
			}
			before, err := os.ReadFile(file)
			if err != nil {
				t.Fatal(err)
			}
			opened, err := storage.OpenAt(h.Space)
			if err == nil {
				_ = opened.Close()
				t.Fatal("the store opened")
			}
			if !strings.Contains(err.Error(), "schema_version ("+strconv.Itoa(version)+")") {
				t.Errorf("the message does not name the version: %v", err)
			}
			after, err := os.ReadFile(file)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(uncounted(before), uncounted(after)) {
				t.Error("the database changed")
			}
		})
	}
}

// uncounted zeroes the header's change counters (bytes 24 to 27 and 92 to 95), which opening the
// database bumps: sqlitex.Open's auto_vacuum pragma writes the first page.
func uncounted(db []byte) []byte {
	out := bytes.Clone(db)
	clear(out[24:28])
	clear(out[92:96])
	return out
}
