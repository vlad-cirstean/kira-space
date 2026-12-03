package clickhouse

import (
	"context"
	"errors"
	"os"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// ClickHouse's own numeric result codes (src/Common/ErrorCodes.cpp@master) — errors.ts's fifteen-
// code table, ported verbatim; only the extraction of the code itself changes (B12).
const (
	notImplemented     = "48"
	unknownDatabase    = "81"
	timeoutExceeded    = "159"
	readonlyCode       = "164"
	settingViolation   = "452"
	unknownUser        = "192"
	wrongPassword      = "193"
	requiredPassword   = "194"
	ipAddressNotAllow  = "195"
	socketTimeout      = "209"
	networkError       = "210"
	tableIsReadOnly    = "242"
	databaseAccessDeny = "291"
	queryWasCancelled  = "394"
	accessDenied       = "497"
	authenticationFail = "516"
)

// codeMessageRE extracts the "Code: N. DB::Exception: ..." envelope from non-2xx bodies and mid-stream
// `__exception__` trailers.
var codeMessageRE = regexp.MustCompile(`Code:\s*(\d+)\.\s*(.*)`)

// extractCodeFromBody is B12's second/third extraction site (the first, the
// X-ClickHouse-Exception-Code header, is read by the caller before falling back to this).
func extractCodeFromBody(body string) (code, message string) {
	trimmed := strings.TrimSpace(body)
	if m := codeMessageRE.FindStringSubmatch(trimmed); m != nil {
		return m[1], strings.TrimSpace(m[2])
	}
	return "", trimmed
}

// serverCode is the Cause of a mapped server error: callers that must tell two errors of one
// adapters code apart (a statement timeout from a socket timeout) read the numeric code from it.
type serverCode string

func (c serverCode) Error() string { return "ClickHouse code " + string(c) }

// codeOf returns the ClickHouse result code mapCode attached to err, or "".
func codeOf(err error) string {
	var c serverCode
	if errors.As(err, &c) {
		return string(c)
	}
	return ""
}

// mapCode maps by numeric code, never message text, from an already-extracted (code, message) pair.
func mapCode(code, message string) error {
	switch code {
	case unknownDatabase:
		return adapters.New(adapters.CodeNotFound, message, serverCode(code))
	case timeoutExceeded, socketTimeout:
		return adapters.New(adapters.CodeTimeout, message, serverCode(code))
	case readonlyCode:
		return adapters.New(adapters.CodeUnsupported, message, adapters.RefusedWrite(serverCode(code)))
	case tableIsReadOnly:
		return adapters.New(adapters.CodeUnsupported, message, serverCode(code))
	case unknownUser, wrongPassword, requiredPassword, authenticationFail, ipAddressNotAllow,
		databaseAccessDeny, accessDenied:
		return adapters.New(adapters.CodeAuth, message, serverCode(code))
	case queryWasCancelled:
		return adapters.New(adapters.CodeCancelled, message, serverCode(code))
	case notImplemented:
		return adapters.New(adapters.CodeQuery, message, serverCode(code))
	case networkError:
		return adapters.New(adapters.CodeConnect, message, serverCode(code))
	default:
		return adapters.New(adapters.CodeQuery, message, serverCode(code))
	}
}

// mapTransportError is the network fallback, derived from Go error types as in postgres/errors.go and
// mysqlfamily/errors.go.
func mapTransportError(err error) error {
	if err == nil {
		return nil
	}
	if errors.Is(err, context.DeadlineExceeded) {
		return adapters.New(adapters.CodeTimeout, err.Error(), err)
	}
	ne := adapters.ClassifyNetError(err)
	if ne.NetTimeout {
		return adapters.New(adapters.CodeTimeout, err.Error(), err)
	}
	if ne.DNS {
		return adapters.New(adapters.CodeConnect, err.Error(), err)
	}
	if ne.OpError != nil {
		if errors.Is(ne.OpError.Err, os.ErrDeadlineExceeded) {
			return adapters.New(adapters.CodeTimeout, err.Error(), err)
		}
		return adapters.New(adapters.CodeConnect, err.Error(), err)
	}
	return adapters.New(adapters.CodeQuery, err.Error(), err)
}

// mapHTTPError reads the X-ClickHouse-Exception-Code header, else the body's leading "Code: N." prefix.
func mapHTTPError(headerCode string, body string) error {
	if headerCode != "" {
		if _, err := strconv.Atoi(headerCode); err == nil {
			_, message := extractCodeFromBody(body)
			return mapCode(headerCode, message)
		}
	}
	code, message := extractCodeFromBody(body)
	return mapCode(code, message)
}

// mapExceptionTrailer handles a 200 response that failed mid-stream: the `__exception__` trailer carries
// the same envelope.
func mapExceptionTrailer(trailer string) error {
	code, message := extractCodeFromBody(trailer)
	return mapCode(code, message)
}
