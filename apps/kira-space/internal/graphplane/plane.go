// Package graphplane serves the git graph bulk data plane: credit-gated chunk streams over one
// connection.
//
// Inbound text frames:
//
//	{"t":"open","id":n,"windowKey":"...","params":{...},"credit":2}
//	{"t":"credit","id":n,"n":1}
//	{"t":"cancel","id":n}
//
// Outbound: a chunk is 0x00 | uint32BE headerLen | header JSON | blob, header
// {"t":"chunk","id":n,"chunk":{...}}; a stream ends with {"t":"end","id":n}, plus "error"
// {code,message} on failure.
package graphplane

import (
	"context"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// Conn is one renderer connection carrying whole frames; *application.StreamConn satisfies it.
type Conn interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}

// OpenFunc serves one opened stream, calling emit per chunk; emit waits for credit and returns the
// ctx error once cancelled.
type OpenFunc func(ctx context.Context, windowKey string, params json.RawMessage, emit func(payload any, blob []byte) error) error

const (
	sendQueueCap  = 16
	blobDiscrimin = 0x00
)

type inFrame struct {
	T         string          `json:"t"`
	ID        int             `json:"id"`
	WindowKey string          `json:"windowKey"`
	Params    json.RawMessage `json:"params"`
	Credit    int             `json:"credit"`
	N         int             `json:"n"`
}

type wireError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

type outHeader struct {
	T     string          `json:"t"`
	ID    int             `json:"id"`
	Chunk json.RawMessage `json:"chunk,omitempty"`
	Error *wireError      `json:"error,omitempty"`
}

type stream struct {
	cancel context.CancelFunc
	gate   *creditGate
}

type plane struct {
	conn     Conn
	open     OpenFunc
	maxFrame int
	strict   bool
	ctx      context.Context

	sendCh chan []byte
	done   chan struct{}
	wg     sync.WaitGroup

	mu      sync.Mutex
	streams map[int]*stream
}

// Serve runs a connection until peer close or ctx end, then cancels every stream; maxFrameBytes (0
// unbounded) caps a chunk frame. strict refuses unknown request fields and answers bad frames.
func Serve(ctx context.Context, conn Conn, open OpenFunc, maxFrameBytes int, strict bool) {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	p := &plane{
		conn:     conn,
		open:     open,
		maxFrame: maxFrameBytes,
		strict:   strict,
		ctx:      ctx,
		sendCh:   make(chan []byte, sendQueueCap),
		done:     make(chan struct{}),
		streams:  map[int]*stream{},
	}
	writerDone := make(chan struct{})
	go func() {
		defer close(writerDone)
		p.writeLoop()
	}()
	for {
		raw, err := conn.Receive()
		if err != nil {
			break
		}
		p.handle(raw)
	}
	cancel()
	p.wg.Wait()
	close(p.done)
	<-writerDone
}

func (p *plane) writeLoop() {
	for {
		select {
		case b := <-p.sendCh:
			_ = p.conn.Send(b)
		case <-p.done:
			return
		}
	}
}

func (p *plane) enqueue(b []byte) {
	select {
	case p.sendCh <- b:
	case <-p.done:
	}
}

func (p *plane) handle(raw []byte) {
	var f inFrame
	unmarshal := json.Unmarshal
	if p.strict {
		unmarshal = jsonx.Strict
	}
	if err := unmarshal(raw, &f); err != nil {
		if p.strict {
			p.refuse(raw, err)
		}
		return
	}
	switch f.T {
	case "open":
		p.handleOpen(f)
	case "credit":
		p.mu.Lock()
		s := p.streams[f.ID]
		p.mu.Unlock()
		if s != nil {
			s.gate.grant(f.N)
		}
	case "cancel":
		p.drop(f.ID)
	default:
		if p.strict {
			p.refuse(raw, fmt.Errorf("unknown frame type %q", f.T))
		}
	}
}

// drop cancels and forgets the stream id, if live.
func (p *plane) drop(id int) {
	p.mu.Lock()
	s := p.streams[id]
	delete(p.streams, id)
	p.mu.Unlock()
	if s != nil {
		s.cancel()
	}
}

// refuse ends the frame's stream with the error, or only logs when the frame has no readable id.
func (p *plane) refuse(raw []byte, cause error) {
	slog.Error("bad request frame", "scope", "graphplane", "err", cause)
	var head struct {
		ID *int `json:"id"`
	}
	if json.Unmarshal(raw, &head) != nil || head.ID == nil {
		return
	}
	p.drop(*head.ID)
	p.sendEnd(*head.ID, ipcerr.BadRequest("graphplane: bad request frame: "+cause.Error()))
}

func (p *plane) handleOpen(f inFrame) {
	ctx, cancel := context.WithCancel(p.ctx)
	s := &stream{cancel: cancel, gate: newCreditGate()}
	p.mu.Lock()
	if _, live := p.streams[f.ID]; live {
		p.mu.Unlock()
		cancel()
		p.sendEnd(f.ID, ipcerr.Contract("graphplane: stream id is already live"))
		return
	}
	p.streams[f.ID] = s
	p.mu.Unlock()
	if f.Credit > 0 {
		s.gate.grant(f.Credit)
	}
	p.wg.Add(1)
	go p.run(ctx, f, s)
}

func (p *plane) run(ctx context.Context, f inFrame, s *stream) {
	defer p.wg.Done()
	emit := func(payload any, blob []byte) error {
		if err := s.gate.acquire(ctx); err != nil {
			return err
		}
		chunk, err := json.Marshal(payload)
		if err != nil {
			return err
		}
		b, err := encodeChunk(outHeader{T: "chunk", ID: f.ID, Chunk: chunk}, blob)
		if err != nil {
			return err
		}
		if p.maxFrame > 0 && len(b) > p.maxFrame {
			return ipcerr.T(ipcerr.CodeFrameTooLarge, "backend.space.gitGraph.frameTooLarge.body", nil)
		}
		p.enqueue(b)
		return nil
	}
	err := p.open(ctx, f.WindowKey, f.Params, emit)
	s.cancel()

	p.mu.Lock()
	live := p.streams[f.ID] == s
	if live {
		delete(p.streams, f.ID)
	}
	p.mu.Unlock()
	if !live {
		return
	}
	p.sendEnd(f.ID, err)
}

func (p *plane) sendEnd(id int, err error) {
	h := outHeader{T: "end", ID: id}
	if err != nil {
		h.Error = wireErrorFrom(err)
	}
	b, merr := json.Marshal(h)
	if merr != nil {
		return
	}
	p.enqueue(b)
}

// encodeChunk lays out 0x00 | uint32BE headerLen | header | blob (plain header JSON for a nil
// blob).
func encodeChunk(h outHeader, blob []byte) ([]byte, error) {
	header, err := json.Marshal(h)
	if err != nil {
		return nil, err
	}
	if blob == nil {
		return header, nil
	}
	out := make([]byte, 0, 1+4+len(header)+len(blob))
	out = append(out, blobDiscrimin)
	var n [4]byte
	binary.BigEndian.PutUint32(n[:], uint32(len(header)))
	out = append(out, n[:]...)
	out = append(out, header...)
	return append(out, blob...), nil
}

func wireErrorFrom(err error) *wireError {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return &wireError{Code: ie.Code, Message: ie.Message}
	}
	return &wireError{Code: string(ipcerr.CodeInternal), Message: err.Error()}
}
