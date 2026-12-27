//go:build !kiratest

package appboot

import "github.com/kirathecat/kira-studio/internal/secrets"

// NewCipher reads or creates the master key in the OS keychain. It can wait on a prompt the user
// answers, so the caller has said hello first: the shell bounds the wait for that alone.
func NewCipher() *secrets.Cipher { return secrets.New() }
