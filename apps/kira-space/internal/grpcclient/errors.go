package grpcclient

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// The four codes this package owns, not adapters.ErrorCode: viewOp.ts's DISCONNECTED_CODES would read a connect
// failure as a lost database connection and pop a Reconnect gate. A non-OK gRPC status is a CallResult with
// err == nil, except codes.Unavailable and context-caused Canceled/DeadlineExceeded.
const (
	CodeBadRequest = string(ipcerr.CodeBadRequest)
	CodeSchema     = string(ipcerr.CodeBadRequest)
	CodeTransport  = string(ipcerr.CodeTransport)
	CodeCancelled  = string(ipcerr.CodeCancelled)
	// CodeTimeout: a server that accepted TCP and then never answered.
	CodeTimeout = string(ipcerr.CodeTimeout)
)

// Error is the one error type this package returns (httpclient.Error plus Partial); Partial is set only for a
// ServerStream that delivered messages before failing, so bridge/grpc.go can record the true partial state.
type Error struct {
	Code    string
	Message string
	Partial *CallResult
}

func (e *Error) Error() string { return e.Message }

func newError(code, message string) *Error { return &Error{Code: code, Message: message} }

// BadRequest is a malformed target, unknown method, request JSON that fails protojson, or illegal metadata key.
func BadRequest(message string) *Error { return newError(CodeBadRequest, message) }

// SchemaError is reflection unavailable, a .proto that will not compile, or a method missing from the schema.
func SchemaError(message string) *Error { return newError(CodeSchema, message) }

// Transport is a dial, TLS or codes.Unavailable failure.
func Transport(message string) *Error { return newError(CodeTransport, message) }

// Timeout is an expiry of this package's own deadline (dial, reflection, unary).
func Timeout(message string) *Error { return newError(CodeTimeout, message) }

// Cancelled is the call's context ending (Stop, or a caller-supplied deadline).
func Cancelled(message string) *Error { return newError(CodeCancelled, message) }
