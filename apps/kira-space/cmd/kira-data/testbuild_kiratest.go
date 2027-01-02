//go:build kiratest

package main

import (
	"fmt"
	"os"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/blocktest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testdoc"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// A test build never touches a keychain: it answers the development key, or no key where the
// test's document names no secret store.
var storageKey keyReader = func(bool) ([]byte, secrets.KeyState, error) {
	doc, err := testdoc.Load()
	if err != nil {
		return nil, "", err
	}
	if doc != nil && doc.Secrets == testopts.SecretsUnavailable {
		return nil, secrets.KeyFailed, nil
	}
	return secrets.DevelopmentKey(), secrets.KeyOK, nil
}

// options is the block's part of the test's document; a bad one ends the program.
func options() testopts.DbMcp {
	doc, err := testdoc.Load()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-data:", err)
		os.Exit(1)
	}
	if doc == nil {
		return testopts.DbMcp{}
	}
	return doc.DbMcp
}

func blockPort() int { return blocktest.Port(options()) }

// extraServices applies the document to the block and adds the block's test calls.
func extraServices(b *goblock.Block) []any {
	calls := blocktest.New(func() *goblock.Block { return b })
	blocktest.Wire(calls, options())
	return []any{calls}
}
