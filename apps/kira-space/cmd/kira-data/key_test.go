package main

import (
	"database/sql"
	"encoding/base64"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

func (r *running) readKey(home string, mayCreate bool) (door.StorageKey, error) {
	var out door.StorageKey
	err := r.call("DoorKey.Read", &out, door.KeyRead{Home: home, MayCreate: mayCreate})
	return out, err
}

func (r *running) readConfirmed(home string, mayCreate bool) (door.StorageKey, error) {
	var out door.StorageKey
	err := r.call("DoorKey.Read", &out, door.KeyRead{Home: home, MayCreate: mayCreate, UserConfirmed: true})
	return out, err
}

func TestKeyIsReadBeforeStartOnly(t *testing.T) {
	r := start(t, "ok", false)
	early := make(chan error, 1)
	go func() { early <- r.call("Probe.Status", nil) }()
	home := t.TempDir()
	got, err := r.readKey(home, true)
	if err != nil || got.State != "ok" || got.Key != door.Secret(base64.StdEncoding.EncodeToString(testKey)) {
		t.Fatalf("before Start: state %q, %v", got.State, err)
	}
	select {
	case err := <-early:
		t.Fatalf("a block call was answered before Start: %v", err)
	default:
	}
	if _, err := r.readKey("relative", true); code(err) != string(ipcerr.CodeContract) {
		t.Errorf("a relative home: %v", err)
	}
	if err := r.startHome(keyed(home)); err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	if err := <-early; err != nil {
		t.Errorf("the held call: %v", err)
	}
	got, err = r.readKey(home, true)
	if code(err) != string(ipcerr.CodeContract) || got.Key != "" {
		t.Errorf("after Start: %v, key sent %t", err, got.Key != "")
	}
}

func TestKeyStatesCrossWithoutAKey(t *testing.T) {
	for _, state := range []secrets.KeyState{
		secrets.KeyMissing, secrets.KeyRefused, secrets.KeyLocked, secrets.KeyMalformed, secrets.KeyFailed,
	} {
		r := start(t, "state:"+string(state), false)
		got, err := r.readKey(t.TempDir(), true)
		if err != nil || got.State != string(state) || got.Key != "" {
			t.Errorf("%s: state %q, %v, key sent %t", state, got.State, err, got.Key != "")
		}
	}
}

// A key read that waits on a prompt never holds up the program's end.
func TestKeyReadInProgressDoesNotBlockQuit(t *testing.T) {
	r := start(t, "key-hang", false)
	go func() { _, _ = r.readKey(t.TempDir(), true) }()
	time.Sleep(200 * time.Millisecond)
	if err := r.conn.Quit(); err != nil {
		t.Fatal(err)
	}
	if err := r.wait(); err != nil {
		t.Errorf("exit: %v\n%s", err, r.stderr)
	}
}

// A new key is asked for only when this side holds no sealed value.
func TestKeyIsNeverMadeOverSealedValues(t *testing.T) {
	seeded := func(statement string) string {
		home := t.TempDir()
		db, err := datastore.Open(home)
		if err != nil {
			t.Fatal(err)
		}
		defer func() { _ = db.Close() }()
		if statement != "" {
			execSQL(t, db, "PRAGMA foreign_keys = OFF")
			execSQL(t, db, statement)
		}
		return home
	}
	broken := t.TempDir()
	if err := os.WriteFile(filepath.Join(broken, datastore.File), []byte("not a database"), 0o600); err != nil {
		t.Fatal(err)
	}
	r := start(t, "key-if-made", false)
	for name, c := range map[string]struct {
		home      string
		mayCreate bool
		want      string
	}{
		"no file":           {t.TempDir(), true, "ok"},
		"an empty file":     {seeded(""), true, "ok"},
		"the core says no":  {t.TempDir(), false, "missing"},
		"an unreadable one": {broken, true, "missing"},
		"a secret": {seeded(`INSERT INTO secret_values (scope, owner, name, value, updated_ms)
			VALUES ('connection', 'c', 'password', 'kira:v3:x', 1)`), true, "missing"},
		"a correlation key": {seeded(`INSERT INTO connections (id, name, kind, mode, color, created_at, updated_at, mask_correlation_key)
			VALUES ('c', 'n', 'postgres', 'm', 'red', 1, 1, 'kira:v3:x')`), true, "missing"},
		"api history": {seeded(`INSERT INTO api_variable_history (id, variable_id, is_secret, recorded_at, secret_value)
			VALUES ('h', 'v', 1, 1, 'kira:v3:x')`), true, "missing"},
		"environment history": {seeded(`INSERT INTO environment_variable_history (id, variable_id, is_secret, recorded_at, secret_value)
			VALUES ('h', 'v', 1, 1, 'kira:v3:x')`), true, "missing"},
	} {
		if got, err := r.readKey(c.home, c.mayCreate); err != nil || got.State != c.want {
			t.Errorf("%s: state %q, %v, want %s", name, got.State, err, c.want)
		}
		// Only the user's confirmation lifts the look at sealed values, and only with mayCreate.
		confirmed := "ok"
		if !c.mayCreate {
			confirmed = "missing"
		}
		if got, err := r.readConfirmed(c.home, c.mayCreate); err != nil || got.State != confirmed {
			t.Errorf("%s, confirmed: state %q, %v, want %s", name, got.State, err, confirmed)
		}
	}
	// A confirmation never replaces an item that exists.
	malformed := start(t, "state:"+string(secrets.KeyMalformed), false)
	if got, err := malformed.readConfirmed(t.TempDir(), true); err != nil || got.State != string(secrets.KeyMalformed) {
		t.Errorf("a malformed item, confirmed: state %q, %v", got.State, err)
	}
}

func execSQL(t *testing.T, db *sql.DB, statement string) {
	t.Helper()
	if _, err := db.Exec(statement); err != nil {
		t.Fatal(err)
	}
}

func TestKeyReadWritesNoKey(t *testing.T) {
	for _, mode := range []string{"ok", "key-panic", "state:refused"} {
		r := start(t, mode, false)
		_, err := r.readKey(t.TempDir(), true)
		if err := r.conn.Quit(); err != nil {
			t.Fatal(err)
		}
		if err := r.wait(); err != nil {
			t.Fatalf("%s: quit: %v\n%s", mode, err, r.stderr)
		}
		text := fmt.Sprint(err) + r.stderr.String()
		for _, secret := range []string{string(testKey), base64.StdEncoding.EncodeToString(testKey)} {
			if strings.Contains(text, secret) {
				t.Errorf("%s: the key was written:\n%s", mode, text)
			}
		}
		if mode == "ok" && !strings.Contains(text, "storage key read") {
			t.Errorf("no read log line, so the check saw no log:\n%s", text)
		}
	}
}
