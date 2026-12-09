package journal

import (
	"bufio"
	"encoding/binary"
	"errors"
	"hash/crc32"
	"io"
)

// Kind is the record type byte.
type Kind uint8

const (
	KindOutput Kind = iota + 1 // PTY bytes
	KindLine                   // pipe stdout or stderr line
	KindHook                   // raw hook body plus terminal id
	KindExit                   // exit code, signal
	KindGap                    // lost range and reason, payload is EncodeGap
	KindMeta                   // resize, spawn args digest
)

func (k Kind) valid() bool { return k >= KindOutput && k <= KindMeta }

// Record is one journal entry. Payload is opaque to the journal except for KindGap.
type Record struct {
	Kind    Kind
	Seq     uint64
	Payload []byte
}

// MaxPayload bounds one record payload; it equals the protocol's max frame.
const MaxPayload = 1 << 20

const crcSize = 4

var castagnoli = crc32.MakeTable(crc32.Castagnoli)

// Wire form: uvarint bodyLen | body | crc32c (LE) over the length prefix and body.
// body = u8 kind | uvarint seq | payload.
func appendRecord(dst []byte, r Record) []byte {
	var seq [binary.MaxVarintLen64]byte
	sn := binary.PutUvarint(seq[:], r.Seq)
	start := len(dst)
	dst = binary.AppendUvarint(dst, uint64(1+sn+len(r.Payload)))
	dst = append(dst, byte(r.Kind))
	dst = append(dst, seq[:sn]...)
	dst = append(dst, r.Payload...)
	return binary.LittleEndian.AppendUint32(dst, crc32.Checksum(dst[start:], castagnoli))
}

var (
	// errTorn: the record is cut short by end of data.
	errTorn = errors.New("journal: torn record")
	// errBad: the record is complete but fails its checks.
	errBad = errors.New("journal: bad record")
)

// decodeRecord reads one record. remaining is the number of bytes left in the file. It returns
// io.EOF on a clean end, errTorn when the record runs past remaining, errBad on a failed check.
// n is the record's encoded size when known, 0 when a garbled length leaves the extent unknown.
func decodeRecord(br *bufio.Reader, remaining int64) (rec Record, n int64, err error) {
	bodyLen, err := readUvarint(br)
	switch {
	case errors.Is(err, io.EOF) && remaining <= 0:
		return rec, 0, io.EOF
	case errors.Is(err, io.EOF), errors.Is(err, io.ErrUnexpectedEOF):
		return rec, 0, errTorn
	case err != nil:
		return rec, 0, err
	}
	prefix := binary.AppendUvarint(nil, bodyLen)
	if bodyLen > uint64(remaining) || uint64(len(prefix))+bodyLen+crcSize > uint64(remaining) {
		return rec, 0, errTorn
	}
	if bodyLen < 2 || bodyLen > MaxPayload+1+binary.MaxVarintLen64 {
		return rec, 0, errBad
	}
	n = int64(len(prefix)) + int64(bodyLen) + crcSize
	buf := make([]byte, bodyLen+crcSize)
	if _, err := io.ReadFull(br, buf); err != nil {
		if errors.Is(err, io.EOF) || errors.Is(err, io.ErrUnexpectedEOF) {
			return rec, 0, errTorn
		}
		return rec, 0, err
	}
	body, sum := buf[:bodyLen], binary.LittleEndian.Uint32(buf[bodyLen:])
	h := crc32.Update(crc32.Update(0, castagnoli, prefix), castagnoli, body)
	kind := Kind(body[0])
	seq, sn := binary.Uvarint(body[1:])
	if h != sum || !kind.valid() || sn <= 0 || seq == 0 {
		return rec, n, errBad
	}
	return Record{Kind: kind, Seq: seq, Payload: body[1+sn:]}, n, nil
}

// GapReason says why a range of records is missing.
type GapReason uint8

const (
	GapRetention GapReason = iota + 1 // output trimmed by retention
	GapDisk                           // output lost while the disk was full
	GapCorrupt                        // records dropped by recover
)

func (r GapReason) String() string {
	switch r {
	case GapRetention:
		return "retention"
	case GapDisk:
		return "disk"
	case GapCorrupt:
		return "corrupt"
	}
	return "unknown"
}

// Gap is the KindGap payload. From and To are the lost seq range, both 0 when unknown. Bytes is
// the lost output size when known.
type Gap struct {
	Reason GapReason
	From   uint64
	To     uint64
	Bytes  uint64
}

// EncodeGap returns the KindGap payload.
func EncodeGap(g Gap) []byte {
	b := []byte{byte(g.Reason)}
	b = binary.AppendUvarint(b, g.From)
	b = binary.AppendUvarint(b, g.To)
	return binary.AppendUvarint(b, g.Bytes)
}

// DecodeGap parses a KindGap payload.
func DecodeGap(p []byte) (Gap, error) {
	if len(p) < 1 || p[0] < byte(GapRetention) || p[0] > byte(GapCorrupt) {
		return Gap{}, errBad
	}
	g := Gap{Reason: GapReason(p[0])}
	p = p[1:]
	for _, dst := range []*uint64{&g.From, &g.To, &g.Bytes} {
		v, n := binary.Uvarint(p)
		if n <= 0 {
			return Gap{}, errBad
		}
		*dst, p = v, p[n:]
	}
	return g, nil
}

// readUvarint reads a uvarint. It returns io.EOF only when no byte was read, io.ErrUnexpectedEOF
// when the varint is cut short and errBad on overflow; other errors are I/O errors.
func readUvarint(br *bufio.Reader) (uint64, error) {
	var v uint64
	for i := 0; i < binary.MaxVarintLen64; i++ {
		b, err := br.ReadByte()
		if err != nil {
			if i > 0 && errors.Is(err, io.EOF) {
				return 0, io.ErrUnexpectedEOF
			}
			return 0, err
		}
		if b < 0x80 {
			if i == binary.MaxVarintLen64-1 && b > 1 {
				return 0, errBad
			}
			return v | uint64(b)<<(7*uint(i)), nil
		}
		v |= uint64(b&0x7f) << (7 * uint(i))
	}
	return 0, errBad
}
