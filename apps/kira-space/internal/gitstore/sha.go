package gitstore

import "encoding/hex"

// hexToBytes decodes a hex sha; a malformed one is a parser bug (git never emits it), so this
// panics rather than thread an error.
func hexToBytes(s string) []byte {
	b, err := hex.DecodeString(s)
	if err != nil {
		panic("gitstore: malformed sha " + s + ": " + err.Error())
	}
	return b
}
