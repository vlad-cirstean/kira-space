package codeworkspace

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"path/filepath"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

const MaxListedFiles = 200_000

// MaxReadBytes is the viewer cap, above the 2 MiB parse cap: showing a big file costs one
// allocation, parsing costs symbols.
const MaxReadBytes = 8 * 1024 * 1024

const binarySniffBytes = 8 * 1024

// FileListing is the wire shape: Paths as git reported them (repo-relative, not NFC-normalized),
// Status from one porcelain snapshot.
type FileListing struct {
	Paths     []string          `json:"paths"`
	Status    map[string]string `json:"status"`
	Truncated bool              `json:"truncated"`
}

// ListFiles lists tracked and untracked-not-ignored files (EnumerateAll) plus one `git status
// --porcelain=v2` snapshot: two sequential spawns, a side-panel refresh.
func ListFiles(ctx context.Context, s *Session) (FileListing, error) {
	paths, err := EnumerateAll(ctx, s.Runner, s.GitPath, s.Root)
	if err != nil {
		return FileListing{}, fmt.Errorf("codeworkspace: list files: %w", err)
	}

	truncated := false
	if len(paths) > MaxListedFiles {
		paths = paths[:MaxListedFiles]
		truncated = true
	}

	status, err := statusOverlay(ctx, s)
	if err != nil {
		return FileListing{}, fmt.Errorf("codeworkspace: list files: %w", err)
	}

	return FileListing{Paths: paths, Status: status, Truncated: truncated}, nil
}

func statusOverlay(ctx context.Context, s *Session) (map[string]string, error) {
	args := porcelain.StatusArgs()
	res, err := gitclient.Run(ctx, s.Runner, s.GitPath, gitclient.Spec{Dir: s.Root, Args: args, ReadOnly: true})
	if cerr := gitclient.Classify(ctx, args, res, err); cerr != nil {
		return nil, fmt.Errorf("git status: %w", cerr)
	}
	splitter := porcelain.NewRecordSplitter(0)
	records, err := splitter.Push(res.Stdout)
	if err != nil {
		return nil, fmt.Errorf("split status: %w", err)
	}
	if flushed := splitter.Flush(); flushed != nil {
		return nil, fmt.Errorf("split status: unterminated trailing bytes: %q", flushed)
	}
	result, err := porcelain.ParseStatus(records)
	if err != nil {
		return nil, fmt.Errorf("parse status: %w", err)
	}

	out := map[string]string{}
	for _, e := range result.Entries {
		switch e.Kind {
		case "untracked":
			out[e.Path] = "?"
		case "ordinary", "renamed":
			// XY collapsed to four values: 'A' and 'D' win over 'M' when staged or unstaged says
			// so.
			out[e.Path] = collapseXY(e.Staged, e.Unstaged)
		case "unmerged":
			// A conflict has no glyph in this set; 'M' is nearest: content differs from HEAD.
			out[e.Path] = "M"
		}
	}
	return out, nil
}

func collapseXY(staged, unstaged byte) string {
	for _, c := range [2]byte{staged, unstaged} {
		switch c {
		case 'A':
			return "A"
		case 'D':
			return "D"
		}
	}
	return "M"
}

// FileContent is the wire shape of the git contract's `file.read` result plus `missing` and
// `language` (from the extension only).
type FileContent struct {
	Kind       string    `json:"kind"` // found | binary | tooLarge | missing | unchanged
	Text       string    `json:"text"`
	Bytes      int       `json:"bytes"`
	LimitBytes int       `json:"limitBytes"`
	Language   string    `json:"language"`
	Stat       *FileStat `json:"stat,omitempty"`
	// NotUTF8 marks found text that is not valid UTF-8: viewable, never editable.
	NotUTF8 bool `json:"notUtf8,omitempty"`
}

// FileStat is the identity a caller keeps to skip resending an unchanged file: size plus SHA-256;
// mtime misses same-size writes.
type FileStat struct {
	Size int64  `json:"size"`
	Hash string `json:"hash"`
}

// ReadFile reads name through svc: binary on a NUL in the first 8 KiB, tooLarge above MaxReadBytes,
// else `missing`.
func ReadFile(svc *fileservice.Service, name string) (FileContent, error) {
	return ReadFileIf(svc, name, nil)
}

// ReadFileIf answers kind "unchanged", with no content, when ifStat still matches; it still reads
// and hashes: the gate saves payload only.
func ReadFileIf(svc *fileservice.Service, name string, ifStat *FileStat) (FileContent, error) {
	limit := FileContent{LimitBytes: MaxReadBytes, Language: languageFor(name)}

	info, err := svc.Stat(name)
	if errors.Is(err, fs.ErrNotExist) {
		limit.Kind = "missing"
		return limit, nil
	}
	if err != nil {
		return FileContent{}, fmt.Errorf("codeworkspace: stat %s: %w", name, err)
	}
	if info.Dir || !info.Mode.IsRegular() {
		limit.Kind = "missing"
		return limit, nil
	}
	if info.Size > MaxReadBytes {
		limit.Kind = "tooLarge"
		limit.Bytes = int(info.Size)
		return limit, nil
	}

	data, _, err := svc.Read(name, MaxReadBytes)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		limit.Kind = "missing"
		return limit, nil
	case errors.Is(err, fileservice.ErrTooLarge):
		limit.Kind = "tooLarge"
		limit.Bytes = int(info.Size)
		return limit, nil
	case err != nil:
		return FileContent{}, fmt.Errorf("codeworkspace: read %s: %w", name, err)
	}

	sniffLen := len(data)
	if sniffLen > binarySniffBytes {
		sniffLen = binarySniffBytes
	}
	if strings.IndexByte(string(data[:sniffLen]), 0) >= 0 {
		limit.Kind = "binary"
		limit.Bytes = len(data)
		return limit, nil
	}

	limit.Stat = &FileStat{Size: int64(len(data)), Hash: hashBytes(data)}
	if ifStat != nil && *ifStat == *limit.Stat {
		limit.Kind = "unchanged"
		return limit, nil
	}
	limit.Kind = "found"
	limit.Bytes = len(data)
	limit.Text = string(data)
	limit.NotUTF8 = !utf8.Valid(data)
	return limit, nil
}

// languageByExt maps a lower-case extension to its Monaco language id; vue and svelte use HTML.
var languageByExt = map[string]string{
	"ts":       "typescript",
	"tsx":      "typescript",
	"mts":      "typescript",
	"cts":      "typescript",
	"js":       "javascript",
	"jsx":      "javascript",
	"mjs":      "javascript",
	"cjs":      "javascript",
	"vue":      "html",
	"svelte":   "html",
	"json":     "json",
	"jsonc":    "json",
	"java":     "java",
	"py":       "python",
	"go":       "go",
	"rs":       "rust",
	"html":     "html",
	"htm":      "html",
	"css":      "css",
	"scss":     "scss",
	"less":     "less",
	"md":       "markdown",
	"markdown": "markdown",
	"yaml":     "yaml",
	"yml":      "yaml",
	"xml":      "xml",
	"sh":       "shell",
	"bash":     "shell",
	"zsh":      "shell",
	"sql":      "sql",
	"ini":      "ini",
	"cfg":      "ini",
	"toml":     "ini",
	"graphql":  "graphql",
	"gql":      "graphql",
	"proto":    "protobuf",
	"kt":       "kotlin",
	"kts":      "kotlin",
	"swift":    "swift",
	"c":        "c",
	"h":        "c",
	"cc":       "cpp",
	"cpp":      "cpp",
	"cxx":      "cpp",
	"hpp":      "cpp",
	"hh":       "cpp",
	"hxx":      "cpp",
	"m":        "objective-c",
	"mm":       "objective-c",
	"rb":       "ruby",
	"php":      "php",
	"pl":       "perl",
	"pm":       "perl",
	"lua":      "lua",
}

// languageFor maps relPath's extension (never sniffed) to the app's Monarch language id, else
// 'plaintext'.
func languageFor(relPath string) string {
	if strings.ToLower(filepath.Base(relPath)) == "dockerfile" {
		return "dockerfile"
	}
	ext := strings.ToLower(strings.TrimPrefix(filepath.Ext(relPath), "."))
	if lang, ok := languageByExt[ext]; ok {
		return lang
	}
	return "plaintext"
}
