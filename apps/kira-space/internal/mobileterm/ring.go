// Package mobileterm lets a phone drive an agent terminal over a WebSocket while the desktop keeps
// its view; one Broker is the terminal.Arbiter.
package mobileterm

const ringCap = 1 << 20

// Ring keeps a terminal's last ringCap bytes under absolute offsets so phones resume; not safe for
// concurrent use.
type Ring struct {
	buf []byte // grows with output up to cap
	end int64  // relative to base
	cap int64
	// base is the first byte's absolute offset, so a rebuilt ring continues the numbering and stale
	// resumes read as overrun.
	base int64
}

func newRing(capacity int, base int64) *Ring {
	return &Ring{cap: int64(capacity), base: base}
}

func (r *Ring) start() int64 { return max(0, r.end-r.cap) }

func (r *Ring) End() int64 { return r.base + r.end }

func (r *Ring) Append(b []byte) {
	if int64(len(b)) > r.cap {
		r.buf = append(r.buf, make([]byte, r.cap-int64(len(r.buf)))...)
		r.end += int64(len(b)) - r.cap
		b = b[int64(len(b))-r.cap:]
	}
	for len(b) > 0 {
		pos := int(r.end % r.cap)
		if pos == len(r.buf) && int64(len(r.buf)) < r.cap {
			n := min(int64(len(b)), r.cap-int64(len(r.buf)))
			r.buf = append(r.buf, b[:n]...)
			r.end += n
			b = b[n:]
			continue
		}
		n := copy(r.buf[pos:], b)
		r.end += int64(n)
		b = b[n:]
	}
}

// ReadFrom returns up to limit bytes from off, reporting overrun when off left the window; next
// follows the data.
func (r *Ring) ReadFrom(off int64, limit int) (data []byte, next int64, overrun bool) {
	off -= r.base
	defer func() { next += r.base }()
	if off < 0 {
		off, overrun = 0, true
	}
	if s := r.start(); off < s {
		off, overrun = s, true
	}
	if off > r.end {
		off = r.end
	}
	n := min(int64(limit), r.end-off)
	if n <= 0 {
		return nil, off, overrun
	}
	data = make([]byte, 0, n)
	for int64(len(data)) < n {
		pos := int((off + int64(len(data))) % r.cap)
		chunk := min(n-int64(len(data)), r.cap-int64(pos))
		data = append(data, r.buf[pos:pos+int(chunk)]...)
	}
	return data, off + n, overrun
}

func (r *Ring) Snapshot() ([]byte, int64) {
	data, next, _ := r.ReadFrom(r.base, int(r.cap))
	return data, next
}
