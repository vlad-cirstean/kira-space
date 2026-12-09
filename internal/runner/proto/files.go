package proto

// File op and watch type ids. 33 and 34 belong to Debug; the batch-2 plan reserves 35 to 47 for
// file ops.
const (
	TypeFileStat     uint = 35
	TypeFileStatus   uint = 36
	TypeFileRead     uint = 37
	TypeFileData     uint = 38
	TypeFileList     uint = 39
	TypeFileEntries  uint = 40
	TypeFileWrite    uint = 41
	TypeFileRemove   uint = 42
	TypeFileRename   uint = 43
	TypeFileDone     uint = 44
	TypeFileWatch    uint = 45
	TypeFileWatching uint = 46
	TypeFileChange   uint = 47
)

// Error codes of file ops. Each maps to one sentinel of the desktop's task file store.
const (
	CodeNotExist      = "notExist"
	CodeExist         = "exist"
	CodeInvalidPath   = "invalidPath"
	CodeUnsafe        = "unsafe"
	CodeTooLarge      = "tooLarge"
	CodeVersion       = "versionConflict"
	CodeWatchDisabled = "watchUnavailable"
)

// Chunk and listing bounds. A frame is at most MaxFrame, so a file crosses the link in FileChunk
// pieces and a listing is cut at MaxListEntries.
const (
	FileChunk      = 512 << 10
	MaxListEntries = 4000
	// MaxUpload is the most a chunked upload may reach when it asks for more than the default read
	// cap (a repository bundle); the runner stages it in a temp file, never in memory.
	MaxUpload = 8 << 30
)

// FileInfo describes one path under a file root. Version is opaque, a token that changes when the
// content may have; Refused says why a symlink, hard link or special file is unusable.
type FileInfo struct {
	Size    int64  `cbor:"size"`
	Version string `cbor:"version"`
	Dir     bool   `cbor:"dir,omitempty"`
	Refused string `cbor:"refused,omitempty"`
}

// FileEntry is one listed path, slash-separated under the root.
type FileEntry struct {
	Rel string `cbor:"rel"`
	FileInfo
}

// FileStat asks for a path's info without reading it. Root is an absolute folder; Path is a clean
// relative slash path under it. The runner refuses every symlink, hard link and special file.
type FileStat struct {
	Head
	Root string `cbor:"root"`
	Path string `cbor:"path"`
}

// FileStatus answers FileStat and the last chunk of FileWrite.
type FileStatus struct {
	Head
	Info FileInfo `cbor:"info"`
}

// FileRead asks for up to FileChunk bytes of a file from Offset. Max is the file size cap: a file
// over it answers Error{tooLarge}.
type FileRead struct {
	Head
	Root   string `cbor:"root"`
	Path   string `cbor:"path"`
	Max    int64  `cbor:"max,omitempty"`
	Offset int64  `cbor:"offset,omitempty"`
}

// FileData answers FileRead. Info is the file's as of this chunk; a changed Version between chunks
// means the file moved under the reader.
type FileData struct {
	Head
	Info   FileInfo `cbor:"info"`
	Offset int64    `cbor:"offset"`
	Data   []byte   `cbor:"data,omitempty"`
	EOF    bool     `cbor:"eof,omitempty"`
}

// FileList asks for every entry under Root in path order. MaxDepth is the deepest listed path in
// segments; a folder at the limit is listed, not entered.
type FileList struct {
	Head
	Root     string `cbor:"root"`
	MaxDepth int    `cbor:"maxDepth,omitempty"`
	MaxFiles int    `cbor:"maxFiles,omitempty"`
}

// FileEntries answers FileList. Over means the listing was cut at the cap and Entries holds the
// first ones.
type FileEntries struct {
	Head
	Entries []FileEntry `cbor:"entries"`
	Over    bool        `cbor:"over,omitempty"`
}

// FileWrite replaces a file whole. A file over FileChunk goes in order as chunks sharing Upload;
// the runner stages them and writes on the Last one. IfSet with IfVersion "" requires absence, a
// version requires that exact current version, no IfSet is unconditional. A chunk that is not the
// last answers FileDone; the last answers FileStatus.
type FileWrite struct {
	Head
	Root      string `cbor:"root"`
	Path      string `cbor:"path"`
	Data      []byte `cbor:"data,omitempty"`
	Upload    string `cbor:"upload,omitempty"`
	Offset    int64  `cbor:"offset,omitempty"`
	Last      bool   `cbor:"last,omitempty"`
	IfSet     bool   `cbor:"ifSet,omitempty"`
	IfVersion string `cbor:"ifVersion,omitempty"`
	// Max is the size a chunked upload may reach; 0 keeps the default read cap, and the runner
	// bounds it by MaxUpload.
	Max int64 `cbor:"max,omitempty"`
}

// FileRemove deletes a file, or a folder with everything in it; a missing path answers
// Error{notExist}.
type FileRemove struct {
	Head
	Root string `cbor:"root"`
	Path string `cbor:"path"`
}

// FileRename moves a file or folder; an existing target answers Error{exist}.
type FileRename struct {
	Head
	Root string `cbor:"root"`
	From string `cbor:"from"`
	To   string `cbor:"to"`
}

// FileDone answers FileRemove, FileRename and a FileWrite chunk that is not the last.
type FileDone struct{ Head }

// FileWatch is the first frame of a watch stream. The runner answers FileWatching, or
// Error{watchUnavailable} when the OS watch cannot start, and then sends FileChange frames until
// the client closes the stream.
type FileWatch struct {
	Head
	Root     string `cbor:"root"`
	MaxDepth int    `cbor:"maxDepth,omitempty"`
}

// FileWatching confirms a watch and names its backend.
type FileWatching struct {
	Head
	Backend string `cbor:"backend"`
}

// FileChange is one coalesced batch of changed paths, slash-separated under the root. Rescan means
// events were lost: list everything again.
type FileChange struct {
	Head
	Paths  []string `cbor:"paths,omitempty"`
	Rescan bool     `cbor:"rescan,omitempty"`
}
