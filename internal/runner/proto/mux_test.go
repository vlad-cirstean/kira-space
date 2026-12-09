package proto

import (
	"net"
	"testing"
	"time"
)

// A stream nobody reads stalls at its own window; the control stream keeps answering.
func TestSlowStreamDoesNotStallControl(t *testing.T) {
	cl, sv := net.Pipe()
	ctx := t.Context()
	type res struct {
		h   *Hello
		err error
	}
	ch := make(chan res, 1)
	go func() {
		h, err := ServerHandshake(ctx, sv, testInfo)
		ch <- res{h, err}
	}()
	if _, err := ClientHandshake(ctx, cl, Hello{Proto: 1, MinProto: 1}); err != nil {
		t.Fatal(err)
	}
	if r := <-ch; r.err != nil {
		t.Fatal(r.err)
	}
	cs, err := NewClientSession(cl)
	if err != nil {
		t.Fatal(err)
	}
	ss, err := NewServerSession(sv)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { cs.Close(); ss.Close() })

	ctlC, err := OpenControl(cs)
	if err != nil {
		t.Fatal(err)
	}
	ctlS, err := AcceptControl(ss)
	if err != nil {
		t.Fatal(err)
	}
	bulkC, err := cs.OpenStream()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := ss.AcceptStream(); err != nil { // never read
		t.Fatal(err)
	}
	wrote := make(chan int, 1)
	go func() {
		n, _ := bulkC.Write(make([]byte, 4<<20)) // blocks at the 256 KiB window; ends on Close
		wrote <- n
	}()
	time.Sleep(100 * time.Millisecond)

	go WriteFrame(ctlC, &Error{Code: "ping", Message: "x"})
	ctlS.SetReadDeadline(time.Now().Add(3 * time.Second))
	m, err := ReadFrame(ctlS)
	if err != nil || m.(*Error).Code != "ping" {
		t.Fatalf("control stream stalled behind bulk stream: %v %v", m, err)
	}
	select {
	case n := <-wrote:
		t.Fatalf("bulk write finished (%d bytes) with no reader", n)
	default:
	}
	cs.Close()
	if n := <-wrote; n >= 4<<20 {
		t.Fatalf("bulk wrote %d bytes without a reader", n)
	}
}
