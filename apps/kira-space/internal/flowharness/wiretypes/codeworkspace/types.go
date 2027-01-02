// Package codeworkspace is the test copy of the wire types of
// apps/kira-space/internal/codeworkspace.
package codeworkspace

type DiffSide struct {
	Kind       string    `json:"kind"`
	Text       string    `json:"text"`
	Bytes      int       `json:"bytes"`
	LimitBytes int       `json:"limitBytes"`
	Stat       *FileStat `json:"stat,omitempty"`
	Oid        string    `json:"oid,omitempty"`
}

type DiffContent struct {
	Path        string   `json:"path"`
	Language    string   `json:"language"`
	Head        DiffSide `json:"head"`
	Worktree    DiffSide `json:"worktree"`
	ContentHash string   `json:"contentHash,omitempty"`
}

type EditContent struct {
	Kind     string `json:"kind"`
	Text     string `json:"text"`
	Hash     string `json:"hash"`
	Language string `json:"language"`
}

type FileContent struct {
	Kind       string    `json:"kind"`
	Text       string    `json:"text"`
	Bytes      int       `json:"bytes"`
	LimitBytes int       `json:"limitBytes"`
	Language   string    `json:"language"`
	Stat       *FileStat `json:"stat,omitempty"`
	NotUTF8    bool      `json:"notUtf8,omitempty"`
	ReadOnly   bool      `json:"readOnly,omitempty"`
}

type FileStat struct {
	Size int64  `json:"size"`
	Hash string `json:"hash"`
}

type FileEntry struct {
	Name string `json:"name"`
	Dir  bool   `json:"dir"`
}

const MaxListedFiles = 200000
const MaxReadBytes = 8388608
