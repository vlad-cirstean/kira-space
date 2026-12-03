// Package page is the Go analogue of the shared page protocol: the columnar TextColumnChunk codec,
// four page-kind builders and the byte-size accounting L2 budgets against. Bulk data crosses as a
// FlatBuffers Frame, not JSON+base64: EncodePage writes a Chunk's buffers into a table decoded
// without copying.
package page

import (
	"encoding/base64"
	"sort"
	"unicode/utf8"
)

const (
	MaxCellBytes = 64 << 10
	MaxPageSize  = 10_000
	// SingleRowMaxBytes is the per-value budget for a one-row page and the ceiling on an object
	// body fetched and rendered.
	SingleRowMaxBytes    = MaxCellBytes * 64
	ObjectBodyEditBytes  = MaxCellBytes * 16
	ObjectUploadMaxBytes = 5 << 30

	// columnEnvelopeBytes is the per-column overhead pageByteSize adds; a measurement, and changing
	// it changes L2 eviction.
	columnEnvelopeBytes = 64
)

// Chunk is the columnar text codec: three exactly-sized buffers, no per-row object.
//
//	text of row i = utf8.decode(Data[Offsets[i]:Offsets[i+1]])
//	row i is NULL  = (Nulls[i>>3] & (1 << (i&7))) != 0
//
// A NULL and an empty string share equal offsets, so only the bitset tells them apart. Offsets and
// Truncated are []uint32 so the generated TypeScript decoder gets a zero-copy Uint32Array view.
type Chunk struct {
	Data      []byte
	Offsets   []uint32
	Nulls     []byte
	Truncated []uint32
	// Binary lists sorted rows whose text is base64 of non-UTF-8 bytes; nil when none.
	Binary []uint32
}

// BytesCell returns b as cell text: as-is if valid UTF-8, else base64 with binary set.
func BytesCell(b []byte) (text string, binary bool) {
	if utf8.Valid(b) {
		return string(b), false
	}
	return base64.StdEncoding.EncodeToString(b), true
}

func bitsetBytes(rowCount int) int {
	return (rowCount + 7) / 8
}

func IsNull(chunk Chunk, row int) bool {
	return chunk.Nulls[row>>3]&(1<<(row&7)) != 0
}

func CellText(chunk Chunk, row int) string {
	return string(chunk.Data[chunk.Offsets[row]:chunk.Offsets[row+1]])
}

// IsTruncated reports whether row was clipped at MaxCellBytes; Truncated is a sorted row-index
// list, binary-searched by the TS side.
func IsTruncated(chunk Chunk, row int) bool {
	i := sort.Search(len(chunk.Truncated), func(i int) bool { return chunk.Truncated[i] >= uint32(row) })
	return i < len(chunk.Truncated) && chunk.Truncated[i] == uint32(row)
}

func IsBinary(chunk Chunk, row int) bool {
	i := sort.Search(len(chunk.Binary), func(i int) bool { return chunk.Binary[i] >= uint32(row) })
	return i < len(chunk.Binary) && chunk.Binary[i] == uint32(row)
}

// ChunkByteSize is the measured byte cost L2 budgets against; the []uint32 switch left it
// unchanged.
func ChunkByteSize(chunk Chunk) int {
	return len(chunk.Data) + len(chunk.Offsets)*4 + len(chunk.Nulls) + len(chunk.Truncated)*4 + len(chunk.Binary)*4
}
