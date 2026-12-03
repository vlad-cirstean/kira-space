package model

import "fmt"

// Collection is one api_collections row minus origin_json; List never selects origin_json or
// request_json.
type Collection struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	SortOrder int    `json:"sortOrder"`
	CreatedAt string `json:"createdAt"`
	UpdatedAt string `json:"updatedAt"`
	// File is the collection file's name in the api folder; "" before projection.
	File string `json:"file"`
}

// CollectionItem denormalizes Method and URL from the saved request so the tree needs no large
// bodies; both "" for folders.
type CollectionItem struct {
	ID           string  `json:"id"`
	CollectionID string  `json:"collectionId"`
	ParentID     *string `json:"parentId"`
	Kind         string  `json:"kind"`
	Name         string  `json:"name"`
	SortOrder    int     `json:"sortOrder"`
	Method       string  `json:"method"`
	URL          string  `json:"url"`
	Protocol     string  `json:"protocol"`
	CreatedAt    string  `json:"createdAt"`
	UpdatedAt    string  `json:"updatedAt"`
}

// Meaningless for a folder, which reads back the 'http' default.
const (
	ItemProtocolHTTP = "http"
	ItemProtocolGrpc = "grpc"
)

// IsCollectionItemProtocol reports whether protocol is one of the two.
func IsCollectionItemProtocol(protocol string) bool {
	return protocol == ItemProtocolHTTP || protocol == ItemProtocolGrpc
}

// Postman has no `type` field, so these item kinds are the app's own.
const (
	CollectionItemFolder  = "folder"
	CollectionItemRequest = "request"
)

// IsCollectionItemKind reports whether kind is one of the two.
func IsCollectionItemKind(kind string) bool {
	return kind == CollectionItemFolder || kind == CollectionItemRequest
}

// SavedRequest is a saved collection request, field-identical to httpRequestTabStateSchema's
// request half; it omits UI-only pane fields.
type SavedRequest struct {
	Method       string           `json:"method"`
	URL          string           `json:"url"`
	Headers      []SavedHeader    `json:"headers"`
	BodyMode     string           `json:"bodyMode"`
	Body         string           `json:"body"` // the `raw` mode's own buffer
	Code         string           `json:"code"` // the `code` mode's own buffer
	CodeLanguage string           `json:"codeLanguage"`
	URLEncoded   []SavedField     `json:"urlEncoded"`
	FormData     []SavedFormField `json:"formData"`
	BinaryFile   *SavedFile       `json:"binaryFile"`
	// ParamDescriptions is a query param's own description, keyed by name.
	ParamDescriptions map[string]string `json:"paramDescriptions"`
}

// SavedHeader keeps an unchecked row via `enabled`, which has no wire counterpart.
type SavedHeader struct {
	Name        string `json:"name"`
	Value       string `json:"value"`
	Enabled     bool   `json:"enabled"`
	Description string `json:"description"`
}

// SavedField is one urlencoded row.
type SavedField struct {
	Name        string `json:"name"`
	Value       string `json:"value"`
	Enabled     bool   `json:"enabled"`
	Description string `json:"description"`
}

// SavedFormField with Kind "file" has a local Path, never bytes; FileName and FileSize avoid disk
// reads.
type SavedFormField struct {
	Name        string `json:"name"`
	Kind        string `json:"kind"`
	Value       string `json:"value"`
	Path        string `json:"path"`
	FileName    string `json:"fileName"`
	FileSize    int64  `json:"fileSize"`
	ContentType string `json:"contentType"`
	Enabled     bool   `json:"enabled"`
	Description string `json:"description"`
}

// SavedFile is the binary (Postman `file`) body's one chosen file — path only, never bytes.
type SavedFile struct {
	Path string `json:"path"`
	Name string `json:"name"`
	Size int64  `json:"size"`
}

// Kept here to keep this package standard-library-only; internal/postman imports it.
var savedBodyModes = map[string]bool{
	"none": true, "raw": true, "code": true, "urlencoded": true, "formdata": true, "file": true,
}

// savedCodeLanguages mirrors CODE_LANGUAGES (packages/shared/domain/http.ts).
var savedCodeLanguages = map[string]bool{
	"javascript": true, "json": true, "html": true, "xml": true,
}

// Validate checks what SQL cannot; failing rows are dropped on read and refused on write.
func (r SavedRequest) Validate() error {
	if r.Method == "" {
		return fmt.Errorf("model: saved request: method is required")
	}
	if !savedBodyModes[r.BodyMode] {
		return fmt.Errorf("model: saved request: unrecognised body mode %q", r.BodyMode)
	}
	if !savedCodeLanguages[r.CodeLanguage] {
		return fmt.Errorf("model: saved request: unrecognised code language %q", r.CodeLanguage)
	}
	return nil
}
