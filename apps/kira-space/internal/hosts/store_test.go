package hosts_test

import (
	"errors"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
)

func newStore(t *testing.T) (*hosts.Store, *storage.DB) {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	db, err := storage.Open()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return &hosts.Store{DB: db.DB}, db
}

// The two refusals the table itself enforces: a name taken, and a host that tasks still use.
func TestStoreNameAndTaskRefusals(t *testing.T) {
	s, db := newStore(t)
	depth := 50
	h, err := s.Create(hosts.Host{Name: "dev", Kind: hosts.KindDocker, SeedDepth: &depth, Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev, SetupScript: "apt-get update"}})
	if err != nil {
		t.Fatal(err)
	}
	got, err := s.Get(h.ID)
	if err != nil || got.Image.SetupScript != "apt-get update" || got.SeedDepth == nil || *got.SeedDepth != 50 {
		t.Fatalf("Get = %+v, %v", got, err)
	}
	if _, err := s.Create(hosts.Host{Name: "dev", Kind: hosts.KindDocker, Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}}); !errors.Is(err, hosts.ErrNameTaken) {
		t.Fatalf("duplicate name = %v, want ErrNameTaken", err)
	}
	h.Image = hosts.ImageSpec{Kind: hosts.ImageCustom, Base: "debian:trixie-slim"}
	h.Name = "dev2"
	if _, err := s.Update(h); err != nil {
		t.Fatal(err)
	}
	if all, err := s.List(); err != nil || len(all) != 1 || all[0].Name != "dev2" || all[0].Image.Base != "debian:trixie-slim" {
		t.Fatalf("List after Update = %+v, %v", all, err)
	}
	if _, err := db.DB.Exec(`INSERT INTO ade_tasks (id, kind, color, created_at, host_id) VALUES ('t1', 'task', 0, 0, ?)`, h.ID); err != nil {
		t.Fatal(err)
	}
	if err := s.Delete(h.ID); !errors.Is(err, hosts.ErrInUse) {
		t.Fatalf("Delete with a task = %v, want ErrInUse", err)
	}
	if _, err := db.DB.Exec(`DELETE FROM ade_tasks WHERE id = 't1'`); err != nil {
		t.Fatal(err)
	}
	if err := s.Delete(h.ID); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Get(h.ID); !errors.Is(err, hosts.ErrNotFound) {
		t.Fatalf("Get after Delete = %v", err)
	}
}
