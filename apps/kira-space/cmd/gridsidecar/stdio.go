package main

// The -stdio transport: the HTTP one's read and count calls, framed over stdin and stdout.
// A frame is uvarint(length), lane byte, uvarint(call id), payload. Lane 0 carries JSON,
// lane 1 raw bytes. A raw reply is cut into chunks; moreFlag marks all but the last.

import (
	"bufio"
	"context"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/internal/ids"
)

const (
	laneJSON = 0
	laneRaw  = 1
	moreFlag = 0x80

	maxChunkBytes   = 64 << 10
	maxRequestBytes = 64 << 10
	maxBlobBytes    = 8 << 20
)

type frame struct {
	lane    byte
	id      uint64
	payload []byte
}

type stdioRequest struct {
	Op    string                        `json:"op"`
	Size  int                           `json:"size"`
	Read  *adapterhost.ReadRequestWire  `json:"read"`
	Count *adapterhost.CountRequestWire `json:"count"`
}

type stdioServer struct {
	a       *app
	control chan frame
	bulk    chan frame
}

// serveStdio runs until in ends, which is how a dead client is noticed.
func serveStdio(ctx context.Context, a *app, in io.Reader, out io.Writer) error {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	s := &stdioServer{a: a, control: make(chan frame, 64), bulk: make(chan frame)}
	writeErr := make(chan error, 1)
	go func() { writeErr <- s.write(ctx, out) }()

	readErr := make(chan error, 1)
	go func() { readErr <- s.read(ctx, bufio.NewReader(in)) }()

	select {
	case err := <-readErr:
		if errors.Is(err, io.EOF) {
			return nil
		}
		return err
	case err := <-writeErr:
		return err
	}
}

func (s *stdioServer) read(ctx context.Context, in *bufio.Reader) error {
	for {
		length, err := binary.ReadUvarint(in)
		if err != nil {
			return err
		}
		if length < 2 || length > maxRequestBytes {
			return fmt.Errorf("bad frame length %d", length)
		}
		body := make([]byte, length)
		if _, err := io.ReadFull(in, body); err != nil {
			return err
		}
		id, n := binary.Uvarint(body[1:])
		if body[0] != laneJSON || n <= 0 {
			return errors.New("bad request frame")
		}
		var req stdioRequest
		if err := json.Unmarshal(body[1+n:], &req); err != nil {
			return fmt.Errorf("request %d: %w", id, err)
		}
		go s.handle(ctx, id, req)
	}
}

// write is the only writer. A waiting JSON frame always goes before the next bulk chunk.
func (s *stdioServer) write(ctx context.Context, out io.Writer) error {
	w := bufio.NewWriterSize(out, 2*maxChunkBytes)
	for {
		var f frame
		select {
		case f = <-s.control:
		default:
			select {
			case f = <-s.control:
			case f = <-s.bulk:
			case <-ctx.Done():
				return nil
			}
		}
		var head [2*binary.MaxVarintLen64 + 1]byte
		var idBytes [binary.MaxVarintLen64]byte
		idLen := binary.PutUvarint(idBytes[:], f.id)
		n := binary.PutUvarint(head[:], uint64(1+idLen+len(f.payload)))
		head[n] = f.lane
		n++
		n += copy(head[n:], idBytes[:idLen])
		if _, err := w.Write(head[:n]); err != nil {
			return err
		}
		if _, err := w.Write(f.payload); err != nil {
			return err
		}
		if err := w.Flush(); err != nil {
			return err
		}
	}
}

func (s *stdioServer) send(ctx context.Context, to chan<- frame, f frame) {
	select {
	case to <- f:
	case <-ctx.Done():
	}
}

func (s *stdioServer) sendJSON(ctx context.Context, id uint64, body any) {
	payload, err := json.Marshal(body)
	if err != nil {
		payload, _ = json.Marshal(map[string]string{"error": err.Error()})
	}
	s.send(ctx, s.control, frame{lane: laneJSON, id: id, payload: payload})
}

func (s *stdioServer) sendRaw(ctx context.Context, id uint64, data []byte) {
	for len(data) > maxChunkBytes {
		s.send(ctx, s.bulk, frame{lane: laneRaw | moreFlag, id: id, payload: data[:maxChunkBytes]})
		data = data[maxChunkBytes:]
	}
	s.send(ctx, s.bulk, frame{lane: laneRaw, id: id, payload: data})
}

func (s *stdioServer) handle(ctx context.Context, id uint64, req stdioRequest) {
	fail := func(err error) { s.sendJSON(ctx, id, map[string]string{"error": err.Error()}) }
	switch {
	case req.Op == "ping":
		s.sendJSON(ctx, id, map[string]bool{"ok": true})
	case req.Op == "count" && req.Count != nil:
		req.Count.OpID, req.Count.ConnectionID = ids.NewID(), connectionID
		if err := req.Count.Validate(); err != nil {
			fail(err)
			return
		}
		resp, err := s.a.dispatcher.Count(ctx, *req.Count)
		if err != nil {
			fail(err)
			return
		}
		s.sendJSON(ctx, id, resp)
	case req.Op == "read" && req.Read != nil:
		// The reply is raw: 8 bytes of Go's own time in microseconds, then the page.
		start := time.Now()
		req.Read.OpID, req.Read.ConnectionID = ids.NewID(), connectionID
		if err := req.Read.Validate(); err != nil {
			fail(err)
			return
		}
		resp, err := s.a.dispatcher.Read(ctx, *req.Read)
		if err != nil {
			fail(err)
			return
		}
		page, err := json.Marshal(resp)
		if err != nil {
			fail(err)
			return
		}
		out := binary.BigEndian.AppendUint64(nil, uint64(time.Since(start).Microseconds()))
		s.sendRaw(ctx, id, append(out, page...))
	case req.Op == "blob" && req.Size >= 0 && req.Size <= maxBlobBytes:
		data := make([]byte, req.Size)
		for i := range data {
			data[i] = byte(uint64(i) + id)
		}
		s.sendRaw(ctx, id, data)
	default:
		fail(fmt.Errorf("unknown request %q", req.Op))
	}
}
