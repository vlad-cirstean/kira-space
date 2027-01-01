//go:build darwin && cgo

package main

import (
	"crypto/rand"
	"errors"
	"fmt"

	"github.com/keybase/go-keychain"
)

// The only item this program touches. There is no argument to name another.
const (
	trialService = "Kira Space Trial"
	trialAccount = "Kira Space Trial"
)

func trialItem() keychain.Item {
	item := keychain.NewItem()
	item.SetSecClass(keychain.SecClassGenericPassword)
	item.SetService(trialService)
	item.SetAccount(trialAccount)
	item.SetSynchronizable(keychain.SynchronizableNo)
	return item
}

// makeItem adds the item with the app's own attributes; an existing one stays.
func makeItem() error {
	key := make([]byte, 32)
	if _, err := rand.Read(key); err != nil {
		return err
	}
	item := trialItem()
	item.SetLabel(trialService)
	item.SetData(key)
	item.SetAccessible(keychain.AccessibleWhenUnlockedThisDeviceOnly)
	err := keychain.AddItem(item)
	if errors.Is(err, keychain.ErrorDuplicateItem) {
		fmt.Println("exists")
		return nil
	}
	if err == nil {
		fmt.Println("made")
	}
	return err
}

// readItem prints the state, code and length of the trial item, never its bytes.
func readItem() error {
	query := trialItem()
	query.SetMatchLimit(keychain.MatchLimitOne)
	query.SetReturnData(true)
	results, err := keychain.QueryItem(query)
	var code keychain.Error
	if err != nil && !errors.As(err, &code) {
		return err
	}
	state, length := "found", 0
	switch {
	case errors.Is(err, keychain.Error(-128)):
		state = "refused"
	case errors.Is(err, keychain.Error(-25308)):
		state = "locked"
	case err != nil:
		state = "failed"
	case len(results) == 0:
		state = "missing"
	default:
		length = len(results[0].Data)
		clear(results[0].Data)
	}
	fmt.Printf("state %s, code %d, length %d\n", state, int(code), length)
	return nil
}

func removeItem() error {
	err := keychain.DeleteItem(trialItem())
	if errors.Is(err, keychain.ErrorItemNotFound) {
		return nil
	}
	return err
}
