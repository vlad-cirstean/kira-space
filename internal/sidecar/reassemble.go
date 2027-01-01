package sidecar

import (
	"bytes"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// Reassembler joins the chunks of each (lane, id) message. The zero value is ready.
type Reassembler struct {
	// Limit, when set, may allow a message more than its lane's limit; asked only for one over it.
	Limit   func(lane Lane, id uint64) int
	partial map[bulkKey]*bytes.Buffer
}

// Add takes one frame. whole means body is a complete message; a message over its lane's limit
// is an error wrapping lenframe.ErrTooLarge.
func (r *Reassembler) Add(f Frame) (body []byte, whole bool, err error) {
	key := bulkKey{f.Lane, f.ID}
	buf := r.partial[key]
	if buf == nil && !f.More {
		return f.Payload, true, nil
	}
	if buf == nil {
		if r.partial == nil {
			r.partial = map[bulkKey]*bytes.Buffer{}
		}
		buf = &bytes.Buffer{}
		r.partial[key] = buf
	}
	if size := buf.Len() + len(f.Payload); size > LaneLimit(f.Lane) {
		limit := LaneLimit(f.Lane)
		if r.Limit != nil {
			limit = max(limit, r.Limit(f.Lane, f.ID))
		}
		if size > limit {
			return nil, false, fmt.Errorf("%w: message over %d bytes", lenframe.ErrTooLarge, limit)
		}
	}
	buf.Write(f.Payload)
	if f.More {
		return nil, false, nil
	}
	delete(r.partial, key)
	return buf.Bytes(), true, nil
}
