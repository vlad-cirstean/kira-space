package wirestream_test

import (
	"io"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// dying takes frames until kill, as the pipe of a backend that is then killed.
type dying struct {
	gone chan struct{}
	once sync.Once
}

func (d *dying) Send([]byte) error { return nil }

func (d *dying) Receive() ([]byte, error) {
	<-d.gone
	return nil, io.ErrUnexpectedEOF
}

func (d *dying) Close() error {
	d.once.Do(func() { close(d.gone) })
	return nil
}

type noCalls struct{ wirestream.GitCalls }

func TestWaitersEndWithTheConnection(t *testing.T) {
	data := &dying{gone: make(chan struct{})}
	ds := wirestream.OpenData(t, data)
	_, read := ds.ReadFire(wirestream.ReadArgs{})
	_ = data.Close()
	if _, err := read(); err == nil {
		t.Fatal("read of an ended connection succeeded")
	}

	graph := &dying{gone: make(chan struct{})}
	gs := wirestream.OpenGit(t, graph, wirestream.GitDeps{Window: "w", Events: flowtest.NewEvents(), Calls: noCalls{}})
	stream := gs.Stream("graph.stream", nil, 1)
	_ = graph.Close()
	if _, ok, err := stream.Next(); ok || err == nil {
		t.Fatalf("stream of an ended connection: ok=%v err=%v", ok, err)
	}
	// Opened after the end: no frame is coming either.
	if _, ok, err := gs.Stream("graph.stream", nil, 1).Next(); ok || err == nil {
		t.Fatalf("stream on an ended connection: ok=%v err=%v", ok, err)
	}
}
