package grpcclient

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// The four codes this package owns, not adapters.ErrorCode: viewOp.ts would read a connect failure
// as a lost database connection. A non-OK gRPC status is a nil-err CallResult, except Unavailable
// and context-caused errors.
const (
	CodeBadRequest = string(ipcerr.CodeBadRequest)
	CodeSchema     = string(ipcerr.CodeBadRequest)
	CodeTransport  = string(ipcerr.CodeTransport)
	CodeCancelled  = string(ipcerr.CodeCancelled)
	// CodeTimeout: a server that accepted TCP and then never answered.
	CodeTimeout = string(ipcerr.CodeTimeout)
)

// Error is this package's one error type: httpclient.Error plus Partial, set for a ServerStream
// failing after messages.
type Error struct {
	Code    string
	Message string
	Partial *CallResult
}

func (e *Error) Error() string { return e.Message }

func newError(code, message string) *Error { return &Error{Code: code, Message: message} }

func BadRequest(message string) *Error { return newError(CodeBadRequest, message) }

func SchemaError(message string) *Error { return newError(CodeSchema, message) }

// Transport is a dial, TLS or codes.Unavailable failure.
func Transport(message string) *Error { return newError(CodeTransport, message) }

// Timeout is an expiry of this package's own deadline (dial, reflection, unary).
func Timeout(message string) *Error { return newError(CodeTimeout, message) }

// Cancelled is the call's context ending (Stop, or a caller-supplied deadline).
func Cancelled(message string) *Error { return newError(CodeCancelled, message) }
