package sidecar_test

import (
	"bytes"
	"testing"

	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// Any input either fails or yields a frame that encodes back to what decodes the same.
func FuzzReadFrame(f *testing.F) {
	for _, body := range []string{"", "{}", `{"t":"quit"}`} {
		f.Add(frame(f, sidecar.LaneControl, body))
	}
	f.Add([]byte{0x02, 0x83, 0x00})
	f.Add([]byte{0xff, 0xff, 0xff, 0xff, 0x0f})
	f.Fuzz(func(t *testing.T, in []byte) {
		got, err := sidecar.ReadFrame(bytes.NewReader(in))
		if err != nil {
			return
		}
		out, err := sidecar.AppendFrame(nil, got)
		if err != nil {
			t.Fatalf("decoded frame does not encode: %v", err)
		}
		again, err := sidecar.ReadFrame(bytes.NewReader(out))
		if err != nil || again.Lane != got.Lane || again.ID != got.ID || again.More != got.More || !bytes.Equal(again.Payload, got.Payload) {
			t.Fatalf("round trip changed %+v into %+v (%v)", got, again, err)
		}
	})
}
