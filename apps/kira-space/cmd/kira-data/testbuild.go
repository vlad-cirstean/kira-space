//go:build !kiratest

package main

import (
	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// A release build changes nothing of the block and reads the keychain.
var storageKey keyReader = secrets.ReadKey

func blockPort() int                     { return 0 }
func extraServices(*goblock.Block) []any { return nil }
