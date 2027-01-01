package rig

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// EmptyBackend is the name under which the test binary plays a backend that does nothing: a right
// hello, every call and closing report refused, no events, no window. A flow test that passes
// against it proves nothing.
const EmptyBackend = "kira-backend-empty"

func runEmptyBackend() int {
	if err := serveEmpty(); err != nil {
		fmt.Fprintln(os.Stderr, EmptyBackend+":", err)
		return 1
	}
	return 0
}

func serveEmpty() error {
	in := bufio.NewReader(os.Stdin)
	broken := make(chan error, 1)
	out := sidecar.NewWriter(os.Stdout, func(err error) { broken <- err })
	defer func() {
		out.Close()
		<-out.Done()
	}()
	send := func(id uint64, v any) error {
		b, err := json.Marshal(v)
		if err != nil {
			return err
		}
		return out.Send(sidecar.LaneControl, id, b)
	}
	if err := send(0, sidecar.HelloMessage{T: sidecar.TypeHello, Protocol: sidecar.Protocol, Schema: api.SchemaHash, App: "empty"}); err != nil {
		return err
	}
	refusal, err := json.Marshal(ipcerr.T(ipcerr.CodeInternal, "backend.space.testing.emptyBackend.body", nil))
	if err != nil {
		return err
	}
	var parts sidecar.Reassembler
	for {
		f, err := sidecar.ReadFrame(in)
		if err != nil {
			return nil // the shell is gone
		}
		body, whole, err := parts.Add(f)
		if err != nil {
			return err
		}
		if !whole || f.Lane != sidecar.LaneControl {
			continue
		}
		var m struct {
			T      string               `json:"t"`
			Stream string               `json:"stream"`
			Event  hostcall.WindowEvent `json:"event"`
		}
		if err := json.Unmarshal(body, &m); err != nil {
			return err
		}
		switch {
		case m.T == sidecar.TypeCall, m.T == sidecar.TypeWindow && m.Event == hostcall.WindowClosing:
			err = send(f.ID, sidecar.ErrorMessage{T: sidecar.TypeError, Error: refusal})
		case m.T == sidecar.TypeOpen:
			err = send(f.ID, sidecar.StreamMessage{T: sidecar.TypeClose, Stream: m.Stream})
		case m.T == sidecar.TypeQuit:
			return nil
		}
		if err != nil {
			return err
		}
		select {
		case err := <-broken:
			return err
		default:
		}
	}
}
