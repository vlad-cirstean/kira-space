// Package httpclient is the request builder's outbound HTTP path: dependency-free, every default
// named, nothing silently rewritten.
package httpclient

import (
	"context"
	"encoding/base64"
	"errors"
	"io"
	"log/slog"
	"mime"
	"net/http"
	"net/http/httputil"
	"net/url"
	"sort"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
)

var validMethods = map[string]bool{
	"GET": true, "POST": true, "PUT": true, "PATCH": true, "DELETE": true, "HEAD": true,
	"OPTIONS": true,
}

// Header is one header; responses come back sorted, one entry per value, as net/http's map loses
// order and duplicates.
type Header struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// Request is the renderer's httpSend wire shape; headers, body and method go out unmodified.
type Request struct {
	Method  string   `json:"method"`
	URL     string   `json:"url"`
	Headers []Header `json:"headers"`
	Body    Body     `json:"body"`
}

// RedirectHop is one followed redirect: the status returned and the URL that returned it.
type RedirectHop struct {
	Status int    `json:"status"`
	URL    string `json:"url"`
}

// Response is Send's wire shape; Body is a string for "utf8" and raw bytes for "base64", as
// encoding/json would corrupt invalid UTF-8.
type Response struct {
	Status        int           `json:"status"`
	StatusText    string        `json:"statusText"`
	Proto         string        `json:"proto"`
	Headers       []Header      `json:"headers"`
	Body          string        `json:"body"`
	BodyEncoding  string        `json:"bodyEncoding"` // "utf8" | "base64"
	BodyBytes     int           `json:"bodyBytes"`
	BodyTruncated bool          `json:"bodyTruncated"`
	ElapsedMs     int           `json:"elapsedMs"`
	FinalURL      string        `json:"finalUrl"`
	Redirects     []RedirectHop `json:"redirects"`
	// Wire is the rendered exchange, a pointer with omitempty so a stripped snapshot has no "wire"
	// key; a dump error leaves it nil.
	Wire *WireExchange `json:"wire,omitempty"`
}

// redirectHeaderNamesCtxKey carries user header names via context so checkRedirect can strip them
// on a cross-host hop.
type redirectHeaderNamesCtxKey struct{}

// sameRedirectHost mirrors net/http (dest may be a subdomain), stricter than registrable domain on
// purpose: a false same-origin leaks a secret.
func sameRedirectHost(from, dest *url.URL) bool {
	fh, dh := strings.ToLower(from.Hostname()), strings.ToLower(dest.Hostname())
	if fh == "" || dh == "" {
		return fh == dh
	}
	return dh == fh || strings.HasSuffix(dh, "."+fh)
}

// effectivePort is u's explicit port, else the scheme default.
func effectivePort(u *url.URL) string {
	if p := u.Port(); p != "" {
		return p
	}
	switch strings.ToLower(u.Scheme) {
	case "http":
		return "80"
	case "https":
		return "443"
	}
	return ""
}

// isPortChange reports a hop to another port on the same host, which net/http treats as
// same-origin; http to https default ports stay same-origin.
func isPortChange(from, dest *url.URL) bool {
	fp, dp := effectivePort(from), effectivePort(dest)
	if fp == dp {
		return false
	}
	return !(fp == "80" && dp == "443" && from.Port() == "" && dest.Port() == "")
}

// transportErrText renders err without the URL: url.Error quotes it with %q, escaping an inlined
// secret so the masker never matches.
func transportErrText(err error) string {
	var ue *url.Error
	if !errors.As(err, &ue) {
		return err.Error()
	}
	inner := ue.Err
	for {
		var nested *url.Error
		if !errors.As(inner, &nested) {
			break
		}
		inner = nested.Err
	}
	return ue.Op + ": " + inner.Error()
}

// isSchemeDowngrade reports an https to http same-host hop; net/http strips sensitive headers by
// hostname only, so callers strip Authorization and Cookie.
func isSchemeDowngrade(from, dest *url.URL) bool {
	return strings.EqualFold(from.Scheme, "https") && strings.EqualFold(dest.Scheme, "http")
}

// HasScheme reports whether s begins with "<scheme>://"; stricter than url.Parse, so resolveURL
// knows to prepend one.
func HasScheme(s string) bool {
	i := strings.Index(s, "://")
	if i <= 0 {
		return false
	}
	for j, c := range s[:i] {
		switch {
		case c >= 'a' && c <= 'z', c >= 'A' && c <= 'Z':
		case j > 0 && (c >= '0' && c <= '9' || c == '+' || c == '.' || c == '-'):
		default:
			return false
		}
	}
	return true
}

// resolveURL defaults a missing scheme to https:// (fail safe, never plaintext) and refuses what
// E_BAD_REQUEST should before a byte goes out.
func resolveURL(raw string) (*url.URL, error) {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		return nil, newErrorT(CodeBadRequest, "backend.studio.http.urlRequired.body", nil, nil)
	}
	if !HasScheme(trimmed) {
		trimmed = "https://" + trimmed
	}
	u, err := url.Parse(trimmed)
	if err != nil {
		return nil, newErrorT(CodeBadRequest, "backend.studio.http.urlInvalid.error", map[string]string{"detail": transportErrText(err)}, err)
	}
	if u.Scheme != "http" && u.Scheme != "https" {
		return nil, newErrorT(CodeBadRequest, "backend.studio.http.urlSchemeUnsupported.body", map[string]string{"scheme": u.Scheme}, nil)
	}
	if u.Host == "" {
		return nil, newErrorT(CodeBadRequest, "backend.studio.http.urlHostMissing.body", nil, nil)
	}
	return u, nil
}

// classifySendErr tells a timeout from a user cancel via sendCtx.Err(), as net/http wraps context
// errors inside *url.Error.
func classifySendErr(sendCtx context.Context, err error) *Error {
	var e *Error
	switch {
	case sendCtx.Err() == context.DeadlineExceeded:
		e = newErrorT(CodeTimeout, "backend.studio.http.requestTimedOut.body", nil, err)
	case sendCtx.Err() != nil:
		e = newErrorT(CodeCancelled, "backend.studio.http.requestCancelled.body", nil, err)
	default:
		e = newError(CodeTransport, transportErrText(err), err)
	}
	return e
}

func headerValue(headers []Header, name string) (string, bool) {
	value, found := "", false
	for _, h := range headers {
		if strings.EqualFold(h.Name, name) {
			value, found = h.Value, true
		}
	}
	return value, found
}

func flattenHeaders(h http.Header) []Header {
	keys := make([]string, 0, len(h))
	for k := range h {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	headers := make([]Header, 0, len(h))
	for _, k := range keys {
		for _, v := range h[k] {
			headers = append(headers, Header{Name: k, Value: v})
		}
	}
	return headers
}

func statusText(status string) string {
	if i := strings.IndexByte(status, ' '); i >= 0 {
		return status[i+1:]
	}
	return ""
}

// Send issues one request, no retry or rewriting; send and body read share one ctx deadline, so
// Stop aborts a body read.
func Send(ctx context.Context, req Request, opts Options) (Response, error) {
	if !validMethods[req.Method] {
		return Response{}, newErrorT(CodeBadRequest, "backend.studio.http.methodUnsupported.body", map[string]string{"method": req.Method}, nil)
	}
	u, err := resolveURL(req.URL)
	if err != nil {
		return Response{}, err
	}
	r := opts.normalize()

	var (
		sendCtx context.Context
		cancel  context.CancelFunc
	)
	if r.timeout > 0 {
		sendCtx, cancel = context.WithTimeout(ctx, r.timeout)
	} else {
		sendCtx, cancel = context.WithCancel(ctx)
	}
	defer cancel()
	// One hop log, inherited across redirects since net/http reuses the ctx; Response.Redirects
	// projects it.
	hl := newHopLog(u.String())
	sendCtx = context.WithValue(sendCtx, hopLogCtxKey{}, hl)

	// Host is never carried in http.Header, so it is assigned to httpReq.Host directly.
	userHeaderNames := make([]string, 0, len(req.Headers))
	for _, h := range req.Headers {
		if strings.EqualFold(h.Name, "Host") {
			continue
		}
		userHeaderNames = append(userHeaderNames, h.Name)
	}
	sendCtx = context.WithValue(sendCtx, redirectHeaderNamesCtxKey{}, userHeaderNames)

	httpReq, formBoundary, defaultContentType, err := prepareRequest(sendCtx, req, u)
	if err != nil {
		return Response{}, err
	}
	applyHeaders(httpReq, req, formBoundary, defaultContentType)
	// The transport auto-adds Accept-Encoding: gzip and decompresses only when the caller set none;
	// we never set it, so a user header passes through.

	// Dumped with body=false: safe for a streaming body, where body=true would buffer a whole
	// upload; the body is composed later, under the cap.
	reqHead, dumpErr := httputil.DumpRequestOut(httpReq, false)

	// One *http.Client per send over a cached *http.Transport: clients are free and vary
	// CheckRedirect and Jar; the transport gives connection reuse.
	client := &http.Client{
		Transport:     transportFor(transportKey{http1: r.http1, skipVerify: !r.sslVerify}),
		CheckRedirect: checkRedirectFor(r),
		Jar:           jarFor(r),
	}

	start := time.Now()
	resp, err := client.Do(httpReq)
	if err != nil {
		return Response{}, classifySendErr(sendCtx, err)
	}
	defer resp.Body.Close()

	data, truncated, readErr := readResponseBody(resp, r.maxResponseBytes)
	if readErr != nil {
		return Response{}, classifySendErr(sendCtx, readErr)
	}
	elapsed := time.Since(start)

	encoding := "utf8"
	bodyStr := string(data)
	if !utf8.Valid(data) {
		encoding = "base64"
		bodyStr = base64.StdEncoding.EncodeToString(data)
	}

	finalURL := u.String()
	if resp.Request != nil && resp.Request.URL != nil {
		finalURL = resp.Request.URL.String()
	}

	return Response{
		Status:        resp.StatusCode,
		StatusText:    statusText(resp.Status),
		Proto:         resp.Proto,
		Headers:       flattenHeaders(resp.Header),
		Body:          bodyStr,
		BodyEncoding:  encoding,
		BodyBytes:     len(data),
		BodyTruncated: truncated,
		ElapsedMs:     int(elapsed.Milliseconds()),
		FinalURL:      finalURL,
		Redirects:     hl.redirectHops(),
		Wire:          buildWireExchange(reqHead, dumpErr, httpReq, resp, req.Body, formBoundary, opts.WireMask),
	}, nil
}

// prepareRequest builds the body and *http.Request, resolving the multipart boundary first: a
// user-typed boundary must drive the framing.
func prepareRequest(sendCtx context.Context, req Request, u *url.URL) (httpReq *http.Request, formBoundary, defaultContentType string, err error) {
	userContentType, hasUserContentType := headerValue(req.Headers, "Content-Type")
	if req.Body.Mode == string(BodyFormData) {
		if hasUserContentType {
			if mt, params, mErr := mime.ParseMediaType(userContentType); mErr == nil && mt == "multipart/form-data" {
				formBoundary = params["boundary"]
			}
		}
		if formBoundary == "" {
			formBoundary = mintBoundary()
		}
	}

	bodyReader, getBody, length, defaultContentType, err := buildBody(req.Body, formBoundary)
	if err != nil {
		return nil, formBoundary, "", err
	}

	httpReq, err = http.NewRequestWithContext(sendCtx, req.Method, u.String(), nil)
	if err != nil {
		if bodyReader != nil {
			_ = bodyReader.Close()
		}
		return nil, formBoundary, defaultContentType, newErrorT(CodeBadRequest, "backend.studio.http.requestBuildFailed.error", map[string]string{"detail": err.Error()}, err)
	}
	// Assigned explicitly: NewRequestWithContext detects only strings, bytes.Reader and Buffer, so
	// streamed modes would lack GetBody and ContentLength.
	if bodyReader != nil {
		httpReq.Body = bodyReader
		httpReq.GetBody = getBody
		httpReq.ContentLength = length
	}
	return httpReq, formBoundary, defaultContentType, nil
}

// applyHeaders special-cases Host and User-Agent, copies the rest, and defaults Content-Type only
// when the user set none.
func applyHeaders(httpReq *http.Request, req Request, formBoundary, defaultContentType string) {
	// net/http ignores Header.Set("Host", ...) and uses req.Host, so a user-typed Host is assigned
	// there.
	hasUserAgent := false
	for _, h := range req.Headers {
		if strings.EqualFold(h.Name, "Host") {
			httpReq.Host = h.Value
			continue
		}
		if strings.EqualFold(h.Name, "User-Agent") {
			hasUserAgent = true
		}
		httpReq.Header.Add(h.Name, h.Value)
	}
	if !hasUserAgent {
		// Go's default "Go-http-client/1.1" misrepresents the app; overridable by the user.
		httpReq.Header.Set("User-Agent", "Kira Space/"+buildinfo.Version)
	}

	// Content-Type defaults only when the user set none (as Postman), except a bare
	// "multipart/form-data": it cannot match the body, so the boundary is appended.
	userContentType, hasUserContentType := headerValue(req.Headers, "Content-Type")
	switch {
	case !hasUserContentType:
		if defaultContentType != "" {
			httpReq.Header.Set("Content-Type", defaultContentType)
		}
	case req.Body.Mode == string(BodyFormData):
		if mt, params, mErr := mime.ParseMediaType(userContentType); mErr == nil && mt == "multipart/form-data" {
			if _, ok := params["boundary"]; !ok {
				httpReq.Header.Set("Content-Type", userContentType+"; boundary="+formBoundary)
			}
		}
	}
}

// readResponseBody reads the body capped at maxResponseBytes (<= 0 unbounded) and reports
// truncation.
func readResponseBody(resp *http.Response, maxResponseBytes int64) (data []byte, truncated bool, err error) {
	var reader io.Reader = resp.Body
	if maxResponseBytes > 0 {
		reader = io.LimitReader(resp.Body, maxResponseBytes+1)
	}
	data, err = io.ReadAll(reader)
	if err != nil {
		return nil, false, err
	}
	if maxResponseBytes > 0 && int64(len(data)) > maxResponseBytes {
		data = data[:maxResponseBytes]
		truncated = true
	}
	return data, truncated, nil
}

// buildWireExchange assembles the rendering; never fatal, as a debugging view must not fail a send:
// errors are logged and leave it nil.
func buildWireExchange(
	reqHead []byte, dumpErr error, httpReq *http.Request, resp *http.Response, body Body, formBoundary string,
	mask *strings.Replacer,
) *WireExchange {
	if dumpErr != nil {
		slog.Warn("rendering the outgoing request failed", "scope", "httpclient", "err", dumpErr)
		return nil
	}
	bodyText, elided, bodyErr := renderRequestBody(body, formBoundary, httpReq.ContentLength, mask)
	if bodyErr != nil {
		slog.Warn("rendering the request body failed", "scope", "httpclient", "err", bodyErr)
		return nil
	}
	responseHead, headErr := renderResponseHead(resp)
	if headErr != nil {
		slog.Warn("rendering the response head failed", "scope", "httpclient", "err", headErr)
		return nil
	}
	return &WireExchange{
		Request:           string(reqHead) + bodyText,
		ResponseHead:      responseHead,
		Fidelity:          classifyFidelity(resp, httpReq),
		RequestBodyElided: elided,
	}
}
