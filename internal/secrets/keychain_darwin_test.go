//go:build darwin && cgo

package secrets

import (
	"bytes"
	"crypto/aes"
	"crypto/cipher"
	"testing"

	"github.com/keybase/go-keychain"
)

// TestRealKeychainRoundTrip covers what the UI suite cannot, the real macOS Keychain under a
// test-only service and account; its build tag excludes it off darwin.
func TestRealKeychainRoundTrip(t *testing.T) {
	const (
		testService = "Kira Space Secrets (test)"
		testAccount = "Kira Space (test)"
	)

	cleanup := func() {
		item := keychain.NewItem()
		item.SetSecClass(keychain.SecClassGenericPassword)
		item.SetService(testService)
		item.SetAccount(testAccount)
		item.SetSynchronizable(keychain.SynchronizableNo)
		_ = keychain.DeleteItem(item) // best-effort; the item may not exist yet
	}
	t.Cleanup(cleanup)
	cleanup() // in case a previous crashed run left the test item behind

	key1, state, err := readKeyIn(testService, testAccount, true)
	if state != KeyOK {
		t.Fatalf("readKeyIn (create): %s (%v)", state, err)
	}
	if len(key1) != keyBytes {
		t.Fatalf("len(key1) = %d, want %d", len(key1), keyBytes)
	}

	key2, state, err := readKeyIn(testService, testAccount, true)
	if state != KeyOK {
		t.Fatalf("readKeyIn (load): %s (%v)", state, err)
	}
	if !bytes.Equal(key1, key2) {
		t.Errorf("second call returned a different key — create-then-load did not round trip")
	}

	block, err := aes.NewCipher(key1)
	if err != nil {
		t.Fatalf("build cipher: %v", err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		t.Fatalf("build GCM: %v", err)
	}
	c := &Cipher{status: Status{Available: true, Backend: BackendKeychain}, aead: aead}
	enc, err := c.Encrypt(ScopeConnection, "hunter2")
	if err != nil {
		t.Fatalf("Encrypt: %v", err)
	}
	got, err := c.Decrypt(ScopeConnection, enc)
	if err != nil || got != "hunter2" {
		t.Errorf("round trip via the real Keychain key = (%q, %v), want (hunter2, nil)", got, err)
	}

	attrQuery := keychain.NewItem()
	attrQuery.SetSecClass(keychain.SecClassGenericPassword)
	attrQuery.SetService(testService)
	attrQuery.SetAccount(testAccount)
	attrQuery.SetSynchronizable(keychain.SynchronizableNo)
	attrQuery.SetMatchLimit(keychain.MatchLimitOne)
	attrQuery.SetReturnAttributes(true)
	results, err := keychain.QueryItem(attrQuery)
	if err != nil {
		t.Fatalf("query attributes: %v", err)
	}
	if len(results) != 1 {
		t.Fatalf("query attributes: got %d results, want 1", len(results))
	}
	t.Logf("real Keychain item attributes: service=%q account=%q label=%q",
		results[0].Service, results[0].Account, results[0].Label)

	if err := loadOrCreateKeyDelete(testService, testAccount); err != nil {
		t.Fatalf("delete before regenerate check: %v", err)
	}
	key3, state, err := readKeyIn(testService, testAccount, true)
	if state != KeyOK {
		t.Fatalf("readKeyIn (recreate): %s (%v)", state, err)
	}
	if bytes.Equal(key1, key3) {
		t.Errorf("recreated key equals the deleted one — expected a fresh random key")
	}
}

// TestRealKeychainReadKey shows the read for another process changes nothing.
func TestRealKeychainReadKey(t *testing.T) {
	const (
		testService = "Kira Space Secrets (test read)"
		testAccount = "Kira Space (test read)"
	)
	cleanup := func() { _ = loadOrCreateKeyDelete(testService, testAccount) }
	t.Cleanup(cleanup)
	cleanup()

	if _, state, err := readKeyIn(testService, testAccount, false); state != KeyMissing {
		t.Fatalf("missing item, no create: %s (%v)", state, err)
	}
	if _, found, err := findKey(testService, testAccount); found || err != nil {
		t.Fatalf("a read without create made an item: %v, %v", found, err)
	}

	wrong := itemQuery(testService, testAccount)
	wrong.SetData([]byte("short"))
	if err := keychain.AddItem(wrong); err != nil {
		t.Fatalf("add a short item: %v", err)
	}
	if key, state, _ := readKeyIn(testService, testAccount, true); state != KeyMalformed || key != nil {
		t.Errorf("a short item: %s", state)
	}
	if data, _, err := findKey(testService, testAccount); err != nil || string(data) != "short" {
		t.Errorf("the short item changed: %d bytes, %v", len(data), err)
	}
}

func loadOrCreateKeyDelete(service, account string) error {
	item := keychain.NewItem()
	item.SetSecClass(keychain.SecClassGenericPassword)
	item.SetService(service)
	item.SetAccount(account)
	item.SetSynchronizable(keychain.SynchronizableNo)
	return keychain.DeleteItem(item)
}
