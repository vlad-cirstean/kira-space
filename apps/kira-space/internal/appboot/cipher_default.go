//go:build !kiratest

package appboot

import "github.com/kirathecat/kira-studio/internal/secrets"

func newCipher() *secrets.Cipher { return secrets.New() }
