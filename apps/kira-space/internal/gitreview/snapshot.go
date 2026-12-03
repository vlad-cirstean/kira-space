package gitreview

import (
	"bytes"
	"compress/flate"
	"fmt"
	"io"
	"sync"
)

// ContentKind is one review_file row's discriminant for what its content column holds.
type ContentKind string

const (
	// ContentText is the only kind that actually stores bytes.
	ContentText ContentKind = "text"
	// ContentBinary: looksBinary at mark time; change detection is exact through tier 0 (blob-oid equality) anyway, so storing bytes buys nothing.
	ContentBinary ContentKind = "binary"
	// ContentTooLarge: over MaxSnapshotBytes, or catfile.ErrTooLarge from the session's gate.
	ContentTooLarge ContentKind = "tooLarge"
	// ContentAbsent — the path did not exist at reviewed_at_sha (reviewed as deleted).
	ContentAbsent ContentKind = "absent"
)

// MaxSnapshotBytes caps the uncompressed content stored: a file too large for gitsession.MaxPatchBytes to render gains nothing from a snapshot.
const MaxSnapshotBytes = 1 << 20

// Compress flate-encodes raw at BestCompression, chosen over gzip because git's blob oid (stored alongside every snapshot) is already a stronger integrity check than gzip's CRC32.
func Compress(raw []byte) ([]byte, error) {
	var buf bytes.Buffer
	w, err := getFlateWriter(&buf)
	if err != nil {
		return nil, err
	}
	defer flateWriters.Put(w)
	if _, err := w.Write(raw); err != nil {
		return nil, fmt.Errorf("gitreview: flate write: %w", err)
	}
	if err := w.Close(); err != nil {
		return nil, fmt.Errorf("gitreview: flate close: %w", err)
	}
	return buf.Bytes(), nil
}

// flateWriters reuses BestCompression writers: allocating one costs ~0.3 ms and dominated a
// many-file review.markMany. Reset yields the same output as a fresh writer.
var flateWriters sync.Pool

func getFlateWriter(dst io.Writer) (*flate.Writer, error) {
	if w, ok := flateWriters.Get().(*flate.Writer); ok {
		w.Reset(dst)
		return w, nil
	}
	w, err := flate.NewWriter(dst, flate.BestCompression)
	if err != nil {
		return nil, fmt.Errorf("gitreview: flate writer: %w", err)
	}
	return w, nil
}

// Decompress flate-decodes compressed and checks its length against want (the content_bytes column), so a corrupt or truncated BLOB is detected, not silently shortened.
func Decompress(compressed []byte, want int) ([]byte, error) {
	if want < 0 || want > MaxSnapshotBytes {
		return nil, fmt.Errorf("gitreview: stored length %d outside 0..%d", want, MaxSnapshotBytes)
	}
	r := flate.NewReader(bytes.NewReader(compressed))
	defer r.Close()
	raw, err := io.ReadAll(io.LimitReader(r, int64(want)+1))
	if err != nil {
		return nil, fmt.Errorf("gitreview: flate decode: %w", err)
	}
	if len(raw) != want {
		return nil, fmt.Errorf("gitreview: decompressed length %d does not match stored length %d", len(raw), want)
	}
	return raw, nil
}
