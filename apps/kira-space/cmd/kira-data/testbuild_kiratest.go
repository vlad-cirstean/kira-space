//go:build kiratest

package main

import (
	"errors"
	"fmt"
	"io/fs"
	"os"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/blocktest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testdoc"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// keyFileVar names a file that stands for the keychain item: absent until a read makes it.
const (
	keyFileVar   = "KIRA_TEST_KEY_FILE"
	testKeyBytes = 32
)

// A test build never touches a keychain: it answers no key where the test's document names no
// secret store, else what keyFileVar holds, else the development key.
var storageKey keyReader = func(create bool) ([]byte, secrets.KeyState, error) {
	doc, err := testdoc.Load()
	if err != nil {
		return nil, "", err
	}
	if doc != nil && doc.Secrets == testopts.SecretsUnavailable {
		return nil, secrets.KeyFailed, nil
	}
	path := os.Getenv(keyFileVar)
	if path == "" {
		return secrets.DevelopmentKey(), secrets.KeyOK, nil
	}
	return fileKey(path, create)
}

func fileKey(path string, create bool) ([]byte, secrets.KeyState, error) {
	key, err := fileservice.HostPrivate().ReadFile(path)
	switch {
	case err == nil && len(key) == testKeyBytes:
		return key, secrets.KeyOK, nil
	case err == nil:
		return nil, secrets.KeyMalformed, nil
	case !errors.Is(err, fs.ErrNotExist):
		return nil, secrets.KeyFailed, err
	case !create:
		return nil, secrets.KeyMissing, nil
	}
	key = []byte(ids.Token(testKeyBytes))
	if err := fileservice.HostPrivate().WriteFile(path, key, 0o600); err != nil {
		return nil, secrets.KeyFailed, err
	}
	return key, secrets.KeyOK, nil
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
