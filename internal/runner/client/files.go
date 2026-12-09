package client

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"

	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// ErrFileMoved means a file changed under a chunked read on every pass.
var ErrFileMoved = errors.New("runner file changed while it was read")

// readPasses is how many times a read starts over when the file's version moves between chunks.
const readPasses = 3

// roundTrip sends req on a fresh stream and returns its one reply. A fresh stream keeps a slow file
// op from holding up the control stream. A *proto.Error reply is returned as the error.
func (c *Conn) roundTrip(ctx context.Context, req proto.Message) (proto.Message, error) {
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	st, err := c.mux.OpenStream()
	if err != nil {
		c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
		return nil, ErrLinkLost
	}
	defer func() { _ = st.Close() }()
	stop := context.AfterFunc(ctx, func() { _ = st.Close() })
	defer stop()
	m, err := exchange(st, bufio.NewReader(st), req)
	if err != nil {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, err
	}
	if e, ok := m.(*proto.Error); ok {
		return nil, e
	}
	return m, nil
}

func exchange(st io.Writer, br *bufio.Reader, req proto.Message) (proto.Message, error) {
	if err := proto.WriteFrame(st, req); err != nil {
		return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	for {
		m, err := proto.ReadFrame(br)
		var unknown *proto.UnknownTypeError
		if errors.As(err, &unknown) {
			continue
		}
		if err != nil {
			return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
		}
		return m, nil
	}
}

// Files is the file ops of one folder on the runner's host. It uses the live link and never waits
// for one: with the runner unreachable every call returns ErrNotLinked at once, and a link that
// dies mid-call gives ErrLinkLost. A write is not repeated for that reason; the caller cannot tell
// whether it landed.
type Files struct {
	c    *Client
	root string
}

// Files returns the file ops of root, an absolute folder on the runner's host.
func (c *Client) Files(root string) *Files { return &Files{c: c, root: root} }

// Root is the folder the ops act in.
func (f *Files) Root() string { return f.root }

func (f *Files) call(ctx context.Context, build proto.Message) (proto.Message, error) {
	conn, err := f.c.live()
	if err != nil {
		return nil, err
	}
	return conn.roundTrip(ctx, build)
}

// Stat returns a path's info without reading it.
func (f *Files) Stat(ctx context.Context, path string) (proto.FileInfo, error) {
	m, err := f.call(ctx, &proto.FileStat{Root: f.root, Path: path})
	if err != nil {
		return proto.FileInfo{}, err
	}
	return m.(*proto.FileStatus).Info, nil
}

// Read returns a file chunk by chunk. When its version moves between chunks the read starts over.
// max is the size cap, 0 for the runner's default.
func (f *Files) Read(ctx context.Context, path string, max int64) ([]byte, proto.FileInfo, error) {
	for range readPasses {
		data, info, steady, err := f.readPass(ctx, path, max)
		if err != nil || steady {
			return data, info, err
		}
	}
	return nil, proto.FileInfo{}, ErrFileMoved
}

func (f *Files) readPass(ctx context.Context, path string, max int64) (data []byte, first proto.FileInfo, steady bool, err error) {
	for off := int64(0); ; {
		m, err := f.call(ctx, &proto.FileRead{Root: f.root, Path: path, Max: max, Offset: off})
		if err != nil {
			return nil, proto.FileInfo{}, false, err
		}
		d := m.(*proto.FileData)
		if off == 0 {
			first = d.Info
			data = make([]byte, 0, min(d.Info.Size, 1<<20))
		} else if d.Info.Version != first.Version {
			return nil, proto.FileInfo{}, false, nil
		}
		data = append(data, d.Data...)
		if d.EOF {
			return data, first, true, nil
		}
		off += int64(len(d.Data))
	}
}

// List returns the entries under the root in path order. over is true when the runner cut the
// listing at maxFiles or at its own bound.
func (f *Files) List(ctx context.Context, maxDepth, maxFiles int) (entries []proto.FileEntry, over bool, err error) {
	m, err := f.call(ctx, &proto.FileList{Root: f.root, MaxDepth: maxDepth, MaxFiles: maxFiles})
	if err != nil {
		return nil, false, err
	}
	l := m.(*proto.FileEntries)
	return l.Entries, l.Over, nil
}

// Write replaces a file whole. ifVersion nil is unconditional, a pointer to "" requires absence.
func (f *Files) Write(ctx context.Context, path string, data []byte, ifVersion *string) (proto.FileInfo, error) {
	w := proto.FileWrite{Root: f.root, Path: path}
	if ifVersion != nil {
		w.IfSet, w.IfVersion = true, *ifVersion
	}
	if len(data) <= proto.FileChunk {
		w.Data = data
		m, err := f.call(ctx, &w)
		if err != nil {
			return proto.FileInfo{}, err
		}
		return m.(*proto.FileStatus).Info, nil
	}
	w.Upload = ids.NewID()
	for off := 0; ; {
		c := w
		end := min(off+proto.FileChunk, len(data))
		c.Data, c.Offset, c.Last = data[off:end], int64(off), end == len(data)
		m, err := f.call(ctx, &c)
		if err != nil {
			return proto.FileInfo{}, err
		}
		if c.Last {
			return m.(*proto.FileStatus).Info, nil
		}
		off = end
	}
}

// WriteStream replaces a file whole from r, which holds exactly size bytes, without holding it in
// memory: chunks go out as they are read. A file over the default read cap asks the runner for a
// larger upload.
func (f *Files) WriteStream(ctx context.Context, path string, r io.Reader, size int64) (proto.FileInfo, error) {
	if size <= proto.FileChunk {
		data, err := io.ReadAll(io.LimitReader(r, size))
		if err != nil {
			return proto.FileInfo{}, err
		}
		return f.Write(ctx, path, data, nil)
	}
	w := proto.FileWrite{Root: f.root, Path: path, Upload: ids.NewID(), Max: size}
	buf := make([]byte, proto.FileChunk)
	for off := int64(0); ; {
		n, err := io.ReadFull(r, buf[:min(int64(len(buf)), size-off)])
		if err != nil {
			return proto.FileInfo{}, fmt.Errorf("read upload at %d of %d: %w", off, size, err)
		}
		c := w
		c.Data, c.Offset, c.Last = buf[:n], off, off+int64(n) == size
		m, err := f.call(ctx, &c)
		if err != nil {
			return proto.FileInfo{}, err
		}
		if c.Last {
			return m.(*proto.FileStatus).Info, nil
		}
		off += int64(n)
	}
}

// Remove deletes a file, or a folder with everything in it; a missing path gives Error{notExist}.
func (f *Files) Remove(ctx context.Context, path string) error {
	_, err := f.call(ctx, &proto.FileRemove{Root: f.root, Path: path})
	return err
}

// Rename moves a file or folder; an existing target gives Error{exist}.
func (f *Files) Rename(ctx context.Context, from, to string) error {
	_, err := f.call(ctx, &proto.FileRename{Root: f.root, From: from, To: to})
	return err
}

// WatchStream is one folder's change feed on one link; it ends with the link.
type WatchStream struct {
	st io.Closer
	br *bufio.Reader
}

// Changes starts a change feed for the root. A runner that cannot watch (OS limits) gives
// Error{watchUnavailable}; the caller lists on a timer instead. maxDepth is the deepest listed
// path in segments, 0 for unlimited.
func (f *Files) Changes(ctx context.Context, maxDepth int) (*WatchStream, error) {
	conn, err := f.c.live()
	if err != nil {
		return nil, err
	}
	return conn.changes(ctx, f.root, maxDepth)
}

func (c *Conn) changes(ctx context.Context, root string, maxDepth int) (*WatchStream, error) {
	st, err := c.mux.OpenStream()
	if err != nil {
		c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
		return nil, ErrLinkLost
	}
	stop := context.AfterFunc(ctx, func() { _ = st.Close() })
	defer stop()
	br := bufio.NewReader(st)
	m, err := exchange(st, br, &proto.FileWatch{Root: root, MaxDepth: maxDepth})
	if err == nil {
		if e, ok := m.(*proto.Error); ok {
			err = e
		}
	}
	if err != nil {
		_ = st.Close()
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, err
	}
	return &WatchStream{st: st, br: br}, nil
}

// Next returns the next batch of changed paths. An error means the stream or link ended.
func (w *WatchStream) Next() (*proto.FileChange, error) {
	for {
		m, err := proto.ReadFrame(w.br)
		var unknown *proto.UnknownTypeError
		if errors.As(err, &unknown) {
			continue
		}
		if err != nil {
			return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
		}
		if ch, ok := m.(*proto.FileChange); ok {
			return ch, nil
		}
	}
}

// Close ends the feed.
func (w *WatchStream) Close() error { return w.st.Close() }
