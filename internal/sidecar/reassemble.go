package sidecar

import (
	"bytes"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// Reassembler joins the chunks of each (lane, id) message. The zero value is ready.
type Reassembler struct {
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
	if limit := LaneLimit(f.Lane); buf.Len()+len(f.Payload) > limit {
		return nil, false, fmt.Errorf("%w: message over %d bytes", lenframe.ErrTooLarge, limit)
	}
	buf.Write(f.Payload)
	if f.More {
		return nil, false, nil
	}
	delete(r.partial, key)
	return buf.Bytes(), true, nil
}
