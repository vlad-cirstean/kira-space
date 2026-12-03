// Package configfs is config-as-files: atomic writes, a debounced watch, a last-good DB projection,
// schema validation and ${ENV}/${secret:name} references.
package configfs

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
)

// MaxFileBytes caps one config file, refused on read and write. Readers pass it to
// fileservice.Read.
const MaxFileBytes = 1 << 20

var ErrTooLarge = errors.New("file is larger than 1 MiB")

// TextHash identifies a file's text for conflict checks; "" for no file.
func TextHash(src []byte) string {
	if len(src) == 0 {
		return ""
	}
	sum := sha256.Sum256(src)
	return hex.EncodeToString(sum[:])
}
