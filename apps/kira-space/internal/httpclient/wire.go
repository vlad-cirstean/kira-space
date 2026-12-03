// wire.go renders "raw" in Go from the real request and response: wire capture is unavailable and a renderer
// cannot know transport-added facts. The request half is exact; the response half is a labelled reconstruction.

package httpclient

import (
	"fmt"
	"mime/multipart"
	"net/http"
	"net/http/httputil"
	"path/filepath"
	"strings"
	"unicode/utf8"
)

// maxWireBodyBytes is 128 KiB, apart from the 256 KiB storage and 10 MiB transfer caps: it bounds a bridge payload
// paid on every send for a view nobody may open.
const maxWireBodyBytes = 128 * 1024

// WireExchange is the Go source of truth for packages/shared/domain/http.ts's HttpWireExchange, which documents every field.
type WireExchange struct {
	Request           string `json:"request"`
	ResponseHead      string `json:"responseHead"`
	Fidelity          string `json:"fidelity"`
	MaskedSecrets     int    `json:"maskedSecrets"`
	RequestBodyElided bool   `json:"requestBodyElided"`
}

// wireProxyFunc is http.ProxyFromEnvironment, a var only so wire_test.go can substitute a fake proxy function.
var wireProxyFunc = http.ProxyFromEnvironment

// classifyFidelity runs after Do returns because resp.ProtoMajor and whether a proxy applied are only known then; it
// calls wireProxyFunc, which the transport consults, so it cannot disagree with the transport.
func classifyFidelity(resp *http.Response, httpReq *http.Request) string {
	if resp.ProtoMajor >= 2 {
		return "http2"
	}
	if proxyURL, err := wireProxyFunc(httpReq); err == nil && proxyURL != nil {
		return "proxied"
	}
	return "exact"
}

// capWireText caps a free-form buffer (raw/code/urlencoded) with a visible marker of how much was cut. mask runs
// first, since a secret straddling the cut would leave an unmasked prefix; nil mask means no secret.
func capWireText(s string, mask *strings.Replacer) (string, bool) {
	if mask != nil {
		s = mask.Replace(s)
	}
	if len(s) <= maxWireBodyBytes {
		return s, false
	}
	// Cut on a rune boundary: a byte cap can split a multi-byte rune into invalid UTF-8.
	cut := maxWireBodyBytes
	for cut > 0 && !utf8.RuneStart(s[cut]) {
		cut--
	}
	return s[:cut] + fmt.Sprintf("\n[… %d more bytes …]", len(s)-cut), true
}

// binaryMarker is the elision marker shared by a `file` body and a formdata file part; the header's own Content-Length
// carries the real size, so it only says which bytes it stands in for.
func binaryMarker(n int64, name string) string {
	if name == "" {
		name = "file"
	}
	return fmt.Sprintf("[… %d bytes of %s …]", n, name)
}

// renderRequestBody dispatches per mode over the Body/formBoundary Send used for the real request; fileContentLength is
// httpReq.ContentLength for a `file` body (buildFile's os.Stat), so head and marker agree without a second Stat.
func renderRequestBody(body Body, formBoundary string, fileContentLength int64, mask *strings.Replacer) (text string, elided bool, err error) {
	mode := body.Mode
	if mode == "" {
		mode = string(BodyNone)
	}
	switch BodyMode(mode) {
	case BodyNone:
		return "", false, nil
	case BodyRaw:
		text, truncated := capWireText(body.Raw, mask)
		return text, truncated, nil
	case BodyCode:
		text, truncated := capWireText(body.Code, mask)
		return text, truncated, nil
	case BodyURLEncoded:
		// The encoded string buildURLEncoded produced, not a re-derivation: the '+'-for-space is what a raw view exists to confirm.
		encoded, encErr := encodeURLEncodedFields(body.URLEncoded)
		if encErr != nil {
			return "", false, encErr
		}
		text, truncated := capWireText(encoded, mask)
		return text, truncated, nil
	case BodyFile:
		return binaryMarker(fileContentLength, filepath.Base(strings.TrimSpace(body.File))), true, nil
	case BodyFormData:
		return renderFormDataBody(body.FormData, formBoundary, mask)
	}
	return "", false, nil
}

// renderFormDataBody is the dry-run trick again with a strings.Builder for countWriter: the identical boundary and
// part headers as the real pass. File payloads become their marker (never read); text parts stay verbatim under the cap.
func renderFormDataBody(fields []FormField, boundary string, mask *strings.Replacer) (string, bool, error) {
	parts, err := prepareFormParts(fields)
	if err != nil {
		return "", false, err
	}
	if boundary == "" {
		boundary = mintBoundary()
	}
	var b strings.Builder
	mw := multipart.NewWriter(&b)
	if err := mw.SetBoundary(boundary); err != nil {
		return "", false, newErrorT(CodeBadRequest, "backend.studio.http.multipartBoundaryInvalid.error", map[string]string{"detail": err.Error()}, err)
	}
	elided := false
	for _, p := range parts {
		part, partErr := mw.CreatePart(formPartHeader(p.field))
		if partErr != nil {
			return "", false, newErrorT(CodeTransport, "backend.studio.http.multipartRenderFailed.error", map[string]string{"detail": partErr.Error()}, partErr)
		}
		if p.field.Kind == "file" {
			if _, err := part.Write([]byte(binaryMarker(p.size, filepath.Base(p.field.Path)))); err != nil {
				return "", false, newErrorT(CodeTransport, "backend.studio.http.multipartRenderFailed.error", map[string]string{"detail": err.Error()}, err)
			}
			elided = true
			continue
		}
		text, truncated := capWireText(p.field.Value, mask)
		if truncated {
			elided = true
		}
		if _, err := part.Write([]byte(text)); err != nil {
			return "", false, newErrorT(CodeTransport, "backend.studio.http.multipartRenderFailed.error", map[string]string{"detail": err.Error()}, err)
		}
	}
	if err := mw.Close(); err != nil {
		return "", false, newErrorT(CodeTransport, "backend.studio.http.multipartRenderFailed.error", map[string]string{"detail": err.Error()}, err)
	}
	return b.String(), elided, nil
}

// renderRequest is the head verbatim from httputil.DumpRequestOut(httpReq, false), exact including Accept-Encoding,
// Content-Length, header order and a Host: override, plus the body appended after its trailing blank line.
func renderRequest(httpReq *http.Request, body Body, formBoundary string, mask *strings.Replacer) (text string, elided bool, err error) {
	head, dumpErr := httputil.DumpRequestOut(httpReq, false)
	if dumpErr != nil {
		return "", false, dumpErr
	}
	bodyText, bodyElided, bodyErr := renderRequestBody(body, formBoundary, httpReq.ContentLength, mask)
	if bodyErr != nil {
		return "", false, bodyErr
	}
	return string(head) + bodyText, bodyElided, nil
}

// renderResponseHead is the status line and headers only, from httputil.DumpResponse(resp, false): a measured
// reconstruction (alphabetised, canonicalised, HTTP/1.1-style header lines for h2).
func renderResponseHead(resp *http.Response) (string, error) {
	head, err := httputil.DumpResponse(resp, false)
	if err != nil {
		return "", err
	}
	return string(head), nil
}
