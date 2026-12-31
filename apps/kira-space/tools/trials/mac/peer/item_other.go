//go:build !darwin || !cgo

package main

import "errors"

var errNoKeychain = errors.New("no keychain on this build")

func makeItem() error { return errNoKeychain }

func removeItem() error { return errNoKeychain }
