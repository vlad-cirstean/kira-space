//go:build darwin && !cgo

package secrets

import "errors"

func loadOrCreateKey() ([]byte, error) {
	return nil, errors.New("secrets: the Keychain is only available on darwin")
}

// ReadKey answers KeyFailed: there is no keychain here.
func ReadKey(bool) ([]byte, KeyState, error) {
	return nil, KeyFailed, errors.New("secrets: the Keychain is only available on darwin")
}
