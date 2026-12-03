package gitstore

import "encoding/hex"

// hexToBytes decodes a hex sha. A malformed sha is a porcelain parser bug (git never emits one), so this panics
// rather than threading an error through Append.
func hexToBytes(s string) []byte {
	b, err := hex.DecodeString(s)
	if err != nil {
		panic("gitstore: malformed sha " + s + ": " + err.Error())
	}
	return b
}
