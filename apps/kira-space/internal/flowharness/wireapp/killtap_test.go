package wireapp

import (
	"bytes"
	"io"
	"testing"

	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

type sink struct{ bytes.Buffer }

func (*sink) Close() error { return nil }

func TestKillHookWaitsForItsRequest(t *testing.T) {
	a := &App{}
	fired := 0
	a.onCall = func() { fired++ }
	var in io.Writer = sentTap{&sink{}, a}

	write := func(id uint64, more bool, payload string) {
		t.Helper()
		frame, err := sidecar.AppendFrame(nil, sidecar.Frame{Lane: sidecar.LaneControl, ID: id, More: more, Payload: []byte(payload)})
		if err == nil {
			_, err = in.Write(frame)
		}
		if err != nil {
			t.Fatal(err)
		}
	}
	tap := func(id uint64, message string) { a.tap(client.Out, sidecar.LaneControl, id, []byte(message)) }

	ack := `{"t":"call","method":"LifecycleService.Flushed","args":[]}`
	tap(1, ack)
	write(1, false, ack)
	call := `{"t":"call","method":"Some.Write","args":[]}`
	tap(2, call)
	if fired != 0 {
		t.Fatal("fired before the write")
	}
	write(3, false, `{"t":"window"}`)
	write(2, true, call[:10])
	if fired != 0 {
		t.Fatalf("fired %d times before the request was whole", fired)
	}
	write(2, false, call[10:])
	write(2, false, `{"t":"cancel"}`)
	if fired != 1 {
		t.Fatalf("fired %d times, want 1", fired)
	}
}
