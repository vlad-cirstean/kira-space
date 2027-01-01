//go:build darwin && cgo

package secrets

import (
	"crypto/rand"
	"errors"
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

func itemQuery(service, account string) keychain.Item {
	query := keychain.NewItem()
	query.SetSecClass(keychain.SecClassGenericPassword)
	query.SetService(service)
	query.SetAccount(account)
	query.SetSynchronizable(keychain.SynchronizableNo)
	return query
}

// findKey reads the item's data; found is false when there is none.
func findKey(service, account string) (data []byte, found bool, err error) {
	query := itemQuery(service, account)
	query.SetMatchLimit(keychain.MatchLimitOne)
	query.SetReturnData(true)
	results, err := keychain.QueryItem(query)
	if err != nil {
		return nil, false, fmt.Errorf("secrets: query keychain item: %w", err)
	}
	// Gotcha 2: not-found is (nil, nil), not an error.
	if len(results) != 1 {
		return nil, false, nil
	}
	return results[0].Data, true, nil
}

// addKey makes a new item. It never changes an existing one.
func addKey(service, account string) ([]byte, error) {
	key := make([]byte, keyBytes)
	if _, err := rand.Read(key); err != nil {
		return nil, fmt.Errorf("secrets: generate key: %w", err)
	}

	item := itemQuery(service, account)
	item.SetLabel(keychainLabel)
	item.SetData(key)
	// The two required attributes: the key must never restore from a backup onto another machine
	// nor reach iCloud Keychain.
	item.SetAccessible(keychain.AccessibleWhenUnlockedThisDeviceOnly)

	if err := keychain.AddItem(item); err != nil {
		// Gotcha 3: AddItem does not upsert, so a concurrent creator surfaces as
		// ErrorDuplicateItem, not an add failure.
		if err == keychain.ErrorDuplicateItem {
			data, found, reErr := findKey(service, account)
			if reErr != nil {
				return nil, fmt.Errorf("secrets: re-query after duplicate item: %w", reErr)
			}
			if !found {
				return nil, errors.New("secrets: duplicate item reported but not found on re-query")
			}
			if len(data) != keyBytes {
				return nil, fmt.Errorf("%w: duplicate item of %d bytes, want %d", errKeyLength, len(data), keyBytes)
			}
			return data, nil
		}
		return nil, fmt.Errorf("secrets: add keychain item: %w", err)
	}
	return key, nil
}

var errKeyLength = errors.New("secrets: the keychain item is not a key")

func loadOrCreateKeyIn(service, account string) ([]byte, error) {
	data, found, err := findKey(service, account)
	if err != nil {
		return nil, err
	}
	if found && len(data) == keyBytes {
		return data, nil
	}
	if found {
		// A foreign or corrupt item of the wrong length: delete it and create anew instead of
		// failing forever.
		if err := keychain.DeleteItem(itemQuery(service, account)); err != nil {
			return nil, fmt.Errorf("secrets: delete malformed keychain item: %w", err)
		}
	}
	return addKey(service, account)
}

// ReadKey reads the storage key for another process, making one only when create is set and none
// exists. An item is never changed or deleted. The error says why a state is not KeyOK.
func ReadKey(create bool) ([]byte, KeyState, error) {
	return readKeyIn(keychainService, keychainAccount, create)
}

func readKeyIn(service, account string, create bool) ([]byte, KeyState, error) {
	data, found, err := findKey(service, account)
	if err == nil && !found {
		if !create {
			return nil, KeyMissing, nil
		}
		data, err = addKey(service, account)
	}
	switch {
	case errors.Is(err, errKeyLength):
		return nil, KeyMalformed, err
	case errors.Is(err, keychain.ErrorUserCanceled):
		return nil, KeyRefused, err
	case errors.Is(err, keychain.ErrorInteractionNotAllowed):
		return nil, KeyLocked, err
	case err != nil:
		return nil, KeyFailed, err
	case len(data) != keyBytes:
		return nil, KeyMalformed, nil
	}
	return data, KeyOK, nil
}
