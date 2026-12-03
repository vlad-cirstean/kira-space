//go:build darwin && cgo

package secrets

import (
	"crypto/rand"
	"fmt"

	"github.com/keybase/go-keychain"
)

const (
	keychainService = "Kira Space Secrets"
	keychainAccount = "Kira Space"
	keychainLabel   = "Kira Space Secrets"
	keyBytes        = 32
)

func loadOrCreateKey() ([]byte, error) {
	return loadOrCreateKeyIn(keychainService, keychainAccount)
}

func loadOrCreateKeyIn(service, account string) ([]byte, error) {
	query := keychain.NewItem()
	query.SetSecClass(keychain.SecClassGenericPassword)
	query.SetService(service)
	query.SetAccount(account)
	query.SetSynchronizable(keychain.SynchronizableNo)
	query.SetMatchLimit(keychain.MatchLimitOne)
	query.SetReturnData(true)

	results, err := keychain.QueryItem(query)
	if err != nil {
		return nil, fmt.Errorf("secrets: query keychain item: %w", err)
	}
	// Gotcha 2: not-found is (nil, nil), not an error.
	if len(results) == 1 && len(results[0].Data) == keyBytes {
		return results[0].Data, nil
	}
	if len(results) == 1 {
		// A foreign or corrupt item of the wrong length: delete it and fall through to create,
		// rather than failing forever.
		staleQuery := keychain.NewItem()
		staleQuery.SetSecClass(keychain.SecClassGenericPassword)
		staleQuery.SetService(service)
		staleQuery.SetAccount(account)
		staleQuery.SetSynchronizable(keychain.SynchronizableNo)
		if err := keychain.DeleteItem(staleQuery); err != nil {
			return nil, fmt.Errorf("secrets: delete malformed keychain item: %w", err)
		}
	}

	key := make([]byte, keyBytes)
	if _, err := rand.Read(key); err != nil {
		return nil, fmt.Errorf("secrets: generate key: %w", err)
	}

	item := keychain.NewItem()
	item.SetSecClass(keychain.SecClassGenericPassword)
	item.SetService(service)
	item.SetAccount(account)
	item.SetLabel(keychainLabel)
	item.SetData(key)
	// The two attributes P52 §6.2 requires: the key must never be restorable from a backup onto
	// another machine, and must never reach iCloud Keychain.
	item.SetSynchronizable(keychain.SynchronizableNo)
	item.SetAccessible(keychain.AccessibleWhenUnlockedThisDeviceOnly)

	if err := keychain.AddItem(item); err != nil {
		// Gotcha 3: AddItem does not upsert — a concurrent creator (or a race with the delete
		// above) surfaces as ErrorDuplicateItem, not a failure to add.
		if err == keychain.ErrorDuplicateItem {
			results, reErr := keychain.QueryItem(query)
			if reErr != nil {
				return nil, fmt.Errorf("secrets: re-query after duplicate item: %w", reErr)
			}
			if len(results) == 1 && len(results[0].Data) == keyBytes {
				return results[0].Data, nil
			}
			if len(results) == 1 {
				return nil, fmt.Errorf("secrets: duplicate item has an unexpected length (%d bytes, want %d)", len(results[0].Data), keyBytes)
			}
			return nil, fmt.Errorf("secrets: duplicate item reported but not found on re-query")
		}
		return nil, fmt.Errorf("secrets: add keychain item: %w", err)
	}
	return key, nil
}
