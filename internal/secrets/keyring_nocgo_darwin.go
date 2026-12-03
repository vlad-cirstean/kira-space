//go:build darwin && !cgo

package secrets

import "errors"

func loadOrCreateKey() ([]byte, error) {
	return nil, errors.New("secrets: the Keychain is only available on darwin")
}
