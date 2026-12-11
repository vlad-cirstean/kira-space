package gitreview

import (
	"bytes"
	"compress/flate"
	"fmt"
	"io"
	"sync"
)

// ContentKind is what a review_file row's content column holds.
type ContentKind string

const (
	// ContentText is the only kind that stores bytes.
	ContentText ContentKind = "text"
	// ContentBinary: looksBinary at mark time; blob-oid equality detects changes anyway.
	ContentBinary ContentKind = "binary"
	// ContentTooLarge: over MaxSnapshotBytes or catfile.ErrTooLarge.
	ContentTooLarge ContentKind = "tooLarge"
	// ContentAbsent: the path did not exist at reviewed_at_sha.
	ContentAbsent ContentKind = "absent"
)

// MaxSnapshotBytes caps stored content; larger files gain nothing from a snapshot.
const MaxSnapshotBytes = 1 << 20

// Compress flate-encodes raw at DefaultCompression; git's blob oid already checks integrity.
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

// flateWriters reuses DefaultCompression writers; allocating one costs ~0.3 ms.
var flateWriters sync.Pool

func getFlateWriter(dst io.Writer) (*flate.Writer, error) {
	if w, ok := flateWriters.Get().(*flate.Writer); ok {
		w.Reset(dst)
		return w, nil
	}
	w, err := flate.NewWriter(dst, flate.DefaultCompression)
	if err != nil {
		return nil, fmt.Errorf("gitreview: flate writer: %w", err)
	}
	return w, nil
}

// Decompress flate-decodes compressed and checks its length against want, so corruption is
// detected.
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
