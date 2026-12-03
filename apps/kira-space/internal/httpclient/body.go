// body.go has one serializer per mode: a reader, a working GetBody for 307/308 replay, an exact
// Content-Length (never chunked) and the default Content-Type.

package httpclient

import (
	"fmt"
	"io"
	"mime/multipart"
	"net/textproto"
	"net/url"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// BodyMode is this app's `mode` spelling; "file" is what the UI calls binary.
type BodyMode string

const (
	BodyNone       BodyMode = "none"
	BodyRaw        BodyMode = "raw"
	BodyCode       BodyMode = "code"
	BodyURLEncoded BodyMode = "urlencoded"
	BodyFormData   BodyMode = "formdata"
	// BodyFile is one local file as the entire body (UI: **binary**).
	BodyFile BodyMode = "file"
)

// validBodyModes: the parity guard reads this exact map[string]bool literal as text, so keep it a
// literal.
var validBodyModes = map[string]bool{
	"none": true, "raw": true, "code": true, "urlencoded": true, "formdata": true, "file": true,
}

// contentTypeByCodeLanguage is the default Content-Type per `code` language; plain `raw` always
// sends text/plain.
var contentTypeByCodeLanguage = map[string]string{
	"javascript": "application/javascript",
	"json":       "application/json",
	"html":       "text/html",
	"xml":        "application/xml",
}

// Field is one urlencoded row.
type Field struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// FormField is one form-data row: Kind "file" uses Path (absolute) and ignores Value; "text" the
// reverse.
type FormField struct {
	Name        string `json:"name"`
	Kind        string `json:"kind"`
	Value       string `json:"value"`
	Path        string `json:"path"`
	ContentType string `json:"contentType"`
}

// Body is a tagged union: Mode selects the member; Raw and Code are separate buffers, so switching
// modes loses neither.
type Body struct {
	Mode         string      `json:"mode"`
	Raw          string      `json:"raw"`
	Code         string      `json:"code"`
	CodeLanguage string      `json:"codeLanguage"`
	URLEncoded   []Field     `json:"urlEncoded"`
	FormData     []FormField `json:"formData"`
	File         string      `json:"file"`
}

// buildBody returns the mode's default contentType, an exact length (never -1) and formBoundary
// (formdata only).
func buildBody(b Body, formBoundary string) (
	body io.ReadCloser, getBody func() (io.ReadCloser, error), length int64, contentType string, err error,
) {
	mode := b.Mode
	if mode == "" {
		// The zero Body{} means no body.
		mode = string(BodyNone)
	}
	if !validBodyModes[mode] {
		return nil, nil, 0, "", newError(CodeContract, "unknown body mode: "+b.Mode, nil)
	}
	switch BodyMode(mode) {
	case BodyNone:
		return nil, nil, 0, "", nil
	case BodyRaw:
		return buildRaw(b.Raw)
	case BodyCode:
		return buildCode(b.Code, b.CodeLanguage)
	case BodyURLEncoded:
		return buildURLEncoded(b.URLEncoded)
	case BodyFile:
		return buildFile(b.File)
	case BodyFormData:
		return buildFormData(b.FormData, formBoundary)
	}
	return nil, nil, 0, "", newError(CodeContract, "unknown body mode: "+b.Mode, nil)
}

// buildRaw is plain text only, always text/plain.
func buildRaw(raw string) (io.ReadCloser, func() (io.ReadCloser, error), int64, string, error) {
	reader := func() io.ReadCloser { return io.NopCloser(strings.NewReader(raw)) }
	return reader(), func() (io.ReadCloser, error) { return reader(), nil },
		int64(len(raw)), "text/plain", nil
}

// buildCode is buildRaw with a Content-Type per code language.
func buildCode(code, codeLanguage string) (io.ReadCloser, func() (io.ReadCloser, error), int64, string, error) {
	reader := func() io.ReadCloser { return io.NopCloser(strings.NewReader(code)) }
	return reader(), func() (io.ReadCloser, error) { return reader(), nil },
		int64(len(code)), contentTypeByCodeLanguage[codeLanguage], nil
}

// encodeURLEncodedFields is shared so wire.go renders the exact string sent; hand-written, as
// url.Values.Encode sorts keys and cannot express a disabled row.
func encodeURLEncodedFields(fields []Field) (string, error) {
	parts := make([]string, 0, len(fields))
	for _, f := range fields {
		if strings.TrimSpace(f.Name) == "" {
			return "", newErrorT(CodeBadRequest, "backend.studio.http.urlencodedFieldNameMissing.body", nil, nil)
		}
		parts = append(parts, url.QueryEscape(f.Name)+"="+url.QueryEscape(f.Value))
	}
	return strings.Join(parts, "&"), nil
}

func buildURLEncoded(fields []Field) (io.ReadCloser, func() (io.ReadCloser, error), int64, string, error) {
	encoded, err := encodeURLEncodedFields(fields)
	if err != nil {
		return nil, nil, 0, "", err
	}
	reader := func() io.ReadCloser { return io.NopCloser(strings.NewReader(encoded)) }
	return reader(), func() (io.ReadCloser, error) { return reader(), nil },
		int64(len(encoded)), "application/x-www-form-urlencoded", nil
}

// buildFile is the binary body: one local file, streamed by Go, never the renderer.
func buildFile(path string) (io.ReadCloser, func() (io.ReadCloser, error), int64, string, error) {
	trimmed := strings.TrimSpace(path)
	if trimmed == "" {
		return nil, nil, 0, "", newErrorT(CodeBadRequest, "backend.studio.http.bodyFileMissing.body", nil, nil)
	}
	info, err := fileservice.Host().Stat(trimmed)
	if err != nil {
		return nil, nil, 0, "", newErrorT(CodeBadRequest, "backend.studio.http.localFileUnreadable.error", map[string]string{"path": trimmed, "detail": err.Error()}, err)
	}
	if info.Dir {
		return nil, nil, 0, "", newErrorT(CodeBadRequest, "backend.studio.http.pathIsDirectory.body", map[string]string{"path": trimmed}, nil)
	}
	f, _, err := fileservice.Host().Open(trimmed)
	if err != nil {
		return nil, nil, 0, "", newErrorT(CodeBadRequest, "backend.studio.http.localFileUnreadable.error", map[string]string{"path": trimmed, "detail": err.Error()}, err)
	}
	getBody := func() (io.ReadCloser, error) {
		reopened, _, openErr := fileservice.Host().Open(trimmed)
		if openErr != nil {
			return nil, openErr
		}
		return reopened, nil
	}
	return f, getBody, info.Size, "", nil
}

// formPart pairs a FormField with its file size resolved once, so a redirect replay reports the
// same Content-Length even if the file changed.
type formPart struct {
	field FormField
	size  int64 // meaningful only when field.Kind == "file"
}

func prepareFormParts(fields []FormField) ([]formPart, error) {
	parts := make([]formPart, 0, len(fields))
	for _, f := range fields {
		if strings.TrimSpace(f.Name) == "" {
			return nil, newErrorT(CodeBadRequest, "backend.studio.http.formFieldNameMissing.body", nil, nil)
		}
		if f.Kind != "file" {
			parts = append(parts, formPart{field: f})
			continue
		}
		trimmed := strings.TrimSpace(f.Path)
		if trimmed == "" {
			return nil, newErrorT(CodeBadRequest, "backend.studio.http.formFieldFileMissing.body", map[string]string{"name": f.Name}, nil)
		}
		info, err := fileservice.Host().Stat(trimmed)
		if err != nil {
			return nil, newErrorT(CodeBadRequest, "backend.studio.http.localFileUnreadable.error", map[string]string{"path": trimmed, "detail": err.Error()}, err)
		}
		if info.Dir {
			return nil, newErrorT(CodeBadRequest, "backend.studio.http.pathIsDirectory.body", map[string]string{"path": trimmed}, nil)
		}
		f.Path = trimmed
		parts = append(parts, formPart{field: f, size: info.Size})
	}
	return parts, nil
}

// quoteEscaper mirrors mime/multipart's unexported one; no other way builds a Content-Disposition
// for a caller-supplied Content-Type.
var quoteEscaper = strings.NewReplacer("\\", "\\\\", `"`, "\\\"")

func formPartHeader(f FormField) textproto.MIMEHeader {
	h := make(textproto.MIMEHeader)
	if f.Kind == "file" {
		filename := filepath.Base(f.Path)
		h.Set("Content-Disposition", fmt.Sprintf(`form-data; name="%s"; filename="%s"`,
			quoteEscaper.Replace(f.Name), quoteEscaper.Replace(filename)))
		ct := f.ContentType
		if ct == "" {
			ct = "application/octet-stream"
		}
		h.Set("Content-Type", ct)
	} else {
		h.Set("Content-Disposition", fmt.Sprintf(`form-data; name="%s"`, quoteEscaper.Replace(f.Name)))
		if f.ContentType != "" {
			h.Set("Content-Type", f.ContentType)
		}
	}
	return h
}

// countWriter measures what a real multipart pass would produce, holding nothing in memory.
type countWriter struct{ n int64 }

func (c *countWriter) Write(p []byte) (int, error) {
	c.n += int64(len(p))
	return len(p), nil
}

// multipartLength is the dry run: the real boundary and part headers into a counting writer, adding
// a file part's os.Stat size.
func multipartLength(parts []formPart, boundary string) (int64, error) {
	cw := &countWriter{}
	mw := multipart.NewWriter(cw)
	if err := mw.SetBoundary(boundary); err != nil {
		return 0, newErrorT(CodeBadRequest, "backend.studio.http.multipartBoundaryInvalid.error", map[string]string{"detail": err.Error()}, err)
	}
	for _, p := range parts {
		part, err := mw.CreatePart(formPartHeader(p.field))
		if err != nil {
			return 0, newErrorT(CodeTransport, "backend.studio.http.multipartBuildFailed.error", map[string]string{"detail": err.Error()}, err)
		}
		if p.field.Kind == "file" {
			cw.n += p.size
			continue
		}
		if _, err := part.Write([]byte(p.field.Value)); err != nil {
			return 0, newErrorT(CodeTransport, "backend.studio.http.multipartBuildFailed.error", map[string]string{"detail": err.Error()}, err)
		}
	}
	if err := mw.Close(); err != nil {
		return 0, newErrorT(CodeTransport, "backend.studio.http.multipartBuildFailed.error", map[string]string{"detail": err.Error()}, err)
	}
	return cw.n, nil
}

// streamFormData streams files via an io.Pipe goroutine; io.CopyN at the prepared size fails a
// shrunk file and truncates a grown one, matching Content-Length.
func streamFormData(parts []formPart, boundary string) *io.PipeReader {
	pr, pw := io.Pipe()
	go func() {
		var werr error
		defer func() { _ = pw.CloseWithError(werr) }()

		mw := multipart.NewWriter(pw)
		if err := mw.SetBoundary(boundary); err != nil {
			werr = err
			return
		}
		for _, p := range parts {
			part, err := mw.CreatePart(formPartHeader(p.field))
			if err != nil {
				werr = err
				return
			}
			if p.field.Kind == "file" {
				f, _, openErr := fileservice.Host().Open(p.field.Path)
				if openErr != nil {
					werr = openErr
					return
				}
				_, copyErr := io.CopyN(part, f, p.size)
				closeErr := f.Close()
				if copyErr != nil {
					werr = copyErr
					return
				}
				if closeErr != nil {
					werr = closeErr
					return
				}
				continue
			}
			if _, err := part.Write([]byte(p.field.Value)); err != nil {
				werr = err
				return
			}
		}
		werr = mw.Close()
	}()
	return pr
}

// mintBoundary returns a fresh boundary with no part written; multipart.NewWriter generates one
// immediately.
func mintBoundary() string {
	return multipart.NewWriter(io.Discard).Boundary()
}

func buildFormData(fields []FormField, boundary string) (
	io.ReadCloser, func() (io.ReadCloser, error), int64, string, error,
) {
	parts, err := prepareFormParts(fields)
	if err != nil {
		return nil, nil, 0, "", err
	}
	if boundary == "" {
		boundary = mintBoundary()
	}
	length, err := multipartLength(parts, boundary)
	if err != nil {
		return nil, nil, 0, "", err
	}
	contentType := "multipart/form-data; boundary=" + boundary
	getBody := func() (io.ReadCloser, error) { return streamFormData(parts, boundary), nil }
	return streamFormData(parts, boundary), getBody, length, contentType, nil
}
