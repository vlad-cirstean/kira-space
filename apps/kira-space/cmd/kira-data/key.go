package main

import (
	"context"
	"encoding/base64"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"runtime/debug"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// keyReader reads the storage key, making one only when create is set and none exists.
type keyReader func(create bool) ([]byte, secrets.KeyState, error)

// keyDoor answers DoorKey.Read. The block never sees it.
type keyDoor struct{ p *program }

// Read hands the core the storage key before Start. It may wait on the system's prompt.
func (k keyDoor) Read(_ context.Context, args door.KeyRead) (door.StorageKey, error) {
	if !filepath.IsAbs(args.Home) {
		return door.StorageKey{}, ipcerr.Contract("DoorKey.Read: home is not an absolute path")
	}
	if !k.p.unstarted() {
		return door.StorageKey{}, errKeyTooLate()
	}
	// Each side checks its own file, so a new item never hides values either one holds, unless the user
	// chose that.
	create := args.MayCreate && (args.UserConfirmed || !goblock.HoldsSealed(filepath.Join(args.Home, datastore.File)))
	key, state, err := readGuarded(k.p.readKey, create)
	defer clear(key)
	if state == "" {
		return door.StorageKey{}, err
	}
	slog.Info("storage key read", "scope", "secrets", "state", string(state), "err", err)
	// A Start that arrived during the prompt ends the chance to hand a key out.
	if !k.p.unstarted() {
		return door.StorageKey{}, errKeyTooLate()
	}
	out := door.StorageKey{State: string(state)}
	if state == secrets.KeyOK {
		out.Key = door.Secret(base64.StdEncoding.EncodeToString(key))
	}
	return out, nil
}

func errKeyTooLate() error { return ipcerr.Contract("DoorKey.Read: DoorLife.Start was already called") }

// readGuarded prints only a panic's type: its value could quote the key. State is empty then.
func readGuarded(read keyReader, create bool) (key []byte, state secrets.KeyState, err error) {
	defer func() {
		if v := recover(); v != nil {
			slog.Error("key read panicked", "scope", "secrets", "type", fmt.Sprintf("%T", v), "stack", string(debug.Stack()))
			key, state, err = nil, "", errors.New("DoorKey.Read: panic")
		}
	}()
	return read(create)
}
