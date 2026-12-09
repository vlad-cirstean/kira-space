package daemon

import (
	"errors"
	"fmt"
	"io"
	"io/fs"
	"path/filepath"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// maxUploads bounds the chunked writes one link may hold open at once.
const maxUploads = 16

// fileBudget is the encoded size a listing stays under, so its frame fits proto.MaxFrame.
const fileBudget = proto.MaxFrame - 64<<10

// uploads holds the chunked writes of one link. Each is a temp file next to its target; closing
// the link discards what never committed.
type uploads struct {
	mu sync.Mutex
	m  map[string]*upload
}

type upload struct {
	root, path string
	pending    *fileservice.Pending
	size       int64
}

// closeAll discards every unfinished upload.
func (u *uploads) closeAll() {
	u.mu.Lock()
	defer u.mu.Unlock()
	for id := range u.m {
		u.discardLocked(id)
	}
}

// fileService returns the rooted service of root: symlinks, hard links and special files refused.
// The root is an absolute clean folder, created when absent, like the local task store.
func fileService(root string) (*fileservice.Service, error) {
	if !filepath.IsAbs(root) || filepath.Clean(root) != root {
		return nil, fmt.Errorf("%w: file root %q", fileservice.ErrInvalidPath, root)
	}
	return fileservice.New(fileservice.Policy{Root: root, Symlinks: fileservice.Refuse, PlainOnly: true})
}

func infoOf(i fileservice.Info) proto.FileInfo {
	return proto.FileInfo{Size: i.Size, Version: string(i.Version), Dir: i.Dir, Refused: i.Refused}
}

// fileError maps a file service failure onto the wire code the desktop store turns back into its
// own sentinel.
func fileError(err error) *proto.Error {
	code := proto.CodeInternal
	var pol *fileservice.PolicyError
	switch {
	case errors.As(err, &pol):
		switch {
		case errors.Is(pol.Kind, fileservice.ErrInvalidPath), errors.Is(pol.Kind, fileservice.ErrEscapes):
			code = proto.CodeInvalidPath
		case errors.Is(pol.Kind, fileservice.ErrUnsafe):
			code = proto.CodeUnsafe
		case errors.Is(pol.Kind, fileservice.ErrTooLarge):
			code = proto.CodeTooLarge
		case errors.Is(pol.Kind, fileservice.ErrConflict):
			code = proto.CodeVersion
		case errors.Is(pol.Kind, fileservice.ErrExist):
			code = proto.CodeExist
		}
	case errors.Is(err, fileservice.ErrInvalidPath):
		code = proto.CodeInvalidPath
	case errors.Is(err, fs.ErrNotExist):
		code = proto.CodeNotExist
	case errors.Is(err, fs.ErrExist):
		code = proto.CodeExist
	}
	return &proto.Error{Code: code, Message: err.Error()}
}

// fileReply answers one file op; ok is false for any other message.
func (c *clientConn) fileReply(m proto.Message) (reply proto.Message, ok bool) {
	var err error
	switch m := m.(type) {
	case *proto.FileStat:
		reply, err = fileStat(m)
	case *proto.FileRead:
		reply, err = fileRead(m)
	case *proto.FileList:
		reply, err = fileList(m)
	case *proto.FileWrite:
		reply, err = c.files.write(m)
	case *proto.FileRemove:
		reply, err = fileRemove(m)
	case *proto.FileRename:
		reply, err = fileRename(m)
	default:
		return nil, false
	}
	if err != nil {
		return fileError(err), true
	}
	return reply, true
}

// rooted resolves root and checks the relative paths against the strict name rule.
func rooted(root string, rels ...string) (*fileservice.Service, error) {
	for _, rel := range rels {
		if err := fileservice.ValidName(rel); err != nil {
			return nil, err
		}
	}
	return fileService(root)
}

func fileStat(m *proto.FileStat) (proto.Message, error) {
	svc, err := rooted(m.Root, m.Path)
	if err != nil {
		return nil, err
	}
	i, err := svc.Stat(m.Path)
	if err != nil {
		return nil, err
	}
	return &proto.FileStatus{Info: infoOf(i)}, nil
}

// fileRead returns one chunk. The whole file is never held: the desktop asks chunk by chunk and
// compares versions to see a file move under it.
func fileRead(m *proto.FileRead) (proto.Message, error) {
	svc, err := rooted(m.Root, m.Path)
	if err != nil {
		return nil, err
	}
	f, i, err := svc.Open(m.Path)
	if err != nil {
		return nil, err
	}
	defer func() { _ = f.Close() }()
	limit := m.Max
	if limit <= 0 {
		limit = fileservice.DefaultMaxRead
	}
	if i.Size > limit {
		return nil, &fileservice.PolicyError{Kind: fileservice.ErrTooLarge, Detail: fmt.Sprintf("%s is %d bytes, the cap is %d", m.Path, i.Size, limit)}
	}
	out := &proto.FileData{Info: infoOf(i), Offset: m.Offset}
	if m.Offset < 0 || m.Offset >= i.Size {
		out.EOF = true
		return out, nil
	}
	buf := make([]byte, min(int64(proto.FileChunk), i.Size-m.Offset))
	n, err := f.ReadAt(buf, m.Offset)
	if err != nil && !errors.Is(err, io.EOF) {
		return nil, err
	}
	out.Data = buf[:n]
	out.EOF = m.Offset+int64(n) >= i.Size
	return out, nil
}

// fileList lists the root as the local store does: a folder the walk entered is not an entry, one
// at the depth limit is.
func fileList(m *proto.FileList) (proto.Message, error) {
	svc, err := fileService(m.Root)
	if err != nil {
		return nil, err
	}
	depth := max(m.MaxDepth, 1)
	limit := proto.MaxListEntries
	if m.MaxFiles > 0 {
		limit = min(m.MaxFiles, limit)
	}
	out := &proto.FileEntries{}
	budget := 0
	err = svc.Walk(".", fileservice.WalkOptions{MaxDepth: depth, MaxFiles: limit}, func(e fileservice.Entry) error {
		if e.Dir && strings.Count(e.Name, "/")+1 < depth {
			return nil
		}
		budget += len(e.Name) + 96
		if budget > fileBudget {
			out.Over = true
			return io.EOF
		}
		out.Entries = append(out.Entries, proto.FileEntry{Rel: e.Name, FileInfo: infoOf(e.Info)})
		return nil
	})
	switch {
	case errors.Is(err, io.EOF):
	case errors.Is(err, fileservice.ErrTooManyFiles):
		out.Over = true
	case err != nil:
		return nil, err
	}
	return out, nil
}

func fileRemove(m *proto.FileRemove) (proto.Message, error) {
	svc, err := rooted(m.Root, m.Path)
	if err != nil {
		return nil, err
	}
	if _, err := svc.Lstat(m.Path); err != nil {
		return nil, err
	}
	if err := svc.RemoveAll(m.Path); err != nil {
		return nil, err
	}
	return &proto.FileDone{}, nil
}

func fileRename(m *proto.FileRename) (proto.Message, error) {
	svc, err := rooted(m.Root, m.From, m.To)
	if err != nil {
		return nil, err
	}
	if err := svc.Rename(m.From, m.To, fileservice.RenameOptions{NoReplace: true}); err != nil {
		return nil, err
	}
	return &proto.FileDone{}, nil
}

// write replaces a file whole. A single chunk writes at once; chunks sharing an Upload stream into
// one temp file that is renamed over the target on the last.
func (u *uploads) write(m *proto.FileWrite) (proto.Message, error) {
	svc, err := rooted(m.Root, m.Path)
	if err != nil {
		return nil, err
	}
	opt := fileservice.WriteOptions{}
	if m.IfSet {
		v := fileservice.Version(m.IfVersion)
		opt.IfVersion = &v
	}
	if m.Upload == "" {
		i, err := svc.Write(m.Path, m.Data, opt)
		if err != nil {
			return nil, err
		}
		return &proto.FileStatus{Info: infoOf(i)}, nil
	}
	up, err := u.chunk(svc, m, opt)
	if err != nil {
		return nil, err
	}
	if !m.Last {
		return &proto.FileDone{}, nil
	}
	if err := recheck(svc, m.Path, opt); err != nil {
		_ = up.Discard()
		return nil, err
	}
	i, err := up.Commit() // Commit cleans its temp file when it fails
	if err != nil {
		return nil, err
	}
	return &proto.FileStatus{Info: infoOf(i)}, nil
}

// recheck compares the condition again just before a chunked write commits: the upload may have run
// for a while, and an agent may have written the file since its first chunk.
func recheck(svc *fileservice.Service, rel string, opt fileservice.WriteOptions) error {
	if opt.IfVersion == nil {
		return nil
	}
	cur := fileservice.Version("")
	switch i, err := svc.Stat(rel); {
	case err == nil:
		cur = i.Version
	case !errors.Is(err, fs.ErrNotExist):
		return err
	}
	if cur != *opt.IfVersion {
		return &fileservice.PolicyError{Kind: fileservice.ErrConflict, Detail: fmt.Sprintf("%s is at version %q, not %q", rel, cur, *opt.IfVersion)}
	}
	return nil
}

// chunk appends one piece to its upload, opening it on the first. The last chunk leaves the
// upload to the caller to commit; a bad chunk discards it.
func (u *uploads) chunk(svc *fileservice.Service, m *proto.FileWrite, opt fileservice.WriteOptions) (*fileservice.Pending, error) {
	u.mu.Lock()
	defer u.mu.Unlock()
	up := u.m[m.Upload]
	if up == nil && m.Offset == 0 && len(u.m) < maxUploads {
		p, err := svc.Create(m.Path, opt)
		if err != nil {
			return nil, err
		}
		up = &upload{root: m.Root, path: m.Path, pending: p}
		if u.m == nil {
			u.m = map[string]*upload{}
		}
		u.m[m.Upload] = up
	}
	if up == nil || up.root != m.Root || up.path != m.Path || up.size != m.Offset ||
		up.size+int64(len(m.Data)) > uploadLimit(m.Max) {
		u.discardLocked(m.Upload)
		return nil, fmt.Errorf("%w: upload %q out of order or over the cap", fileservice.ErrInvalidPath, m.Upload)
	}
	if _, err := up.pending.Write(m.Data); err != nil {
		u.discardLocked(m.Upload)
		return nil, err
	}
	up.size += int64(len(m.Data))
	if m.Last {
		delete(u.m, m.Upload)
	}
	return up.pending, nil
}

// uploadLimit is the size a chunked upload may reach: the default read cap, or what it asked for
// up to proto.MaxUpload.
func uploadLimit(asked int64) int64 {
	return min(max(asked, fileservice.DefaultMaxRead), proto.MaxUpload)
}

func (u *uploads) discardLocked(id string) {
	if up := u.m[id]; up != nil {
		_ = up.pending.Discard()
		delete(u.m, id)
	}
}
