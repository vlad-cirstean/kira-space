package grpcclient

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// The four codes this package owns, deliberately not adapters.ErrorCode (viewOp.ts's DISCONNECTED_CODES
// would read a connect failure as "the database connection is gone" and pop a Reconnect gate), like
// httpclient's closed vocabulary. A non-OK gRPC status is not one of them, except codes.Unavailable
// (refused connection, TLS failure, plaintext/TLS mismatch) and context-caused Canceled/DeadlineExceeded;
// any other server answer (PermissionDenied, NotFound, ...) is a CallResult with
// Code/CodeName/StatusMessage and err == nil.
const (
	CodeBadRequest = string(ipcerr.CodeBadRequest)
	CodeSchema     = string(ipcerr.CodeBadRequest)
	CodeTransport  = string(ipcerr.CodeTransport)
	CodeCancelled  = string(ipcerr.CodeCancelled)
	// CodeTimeout: a server that accepted TCP and then never answered.
	CodeTimeout = string(ipcerr.CodeTimeout)
)

// Error is the one error type this package returns (httpclient.Error's shape plus Partial). Partial is
// non-nil only for a ServerStream that delivered messages before failing or being cancelled: the counts,
// header and trailer so far, so bridge/grpc.go can record a history entry and push a terminal event with
// the true partial state.
type Error struct {
	Code    string
	Message string
	Partial *CallResult
}

func (e *Error) Error() string { return e.Message }

func newError(code, message string) *Error { return &Error{Code: code, Message: message} }

// BadRequest — a malformed target, an unknown method, a request JSON that fails protojson, or an
// illegal metadata key.
func BadRequest(message string) *Error { return newError(CodeBadRequest, message) }

// SchemaError — reflection unavailable, a .proto that will not compile, or a method not present in
// the resolved schema.
func SchemaError(message string) *Error { return newError(CodeSchema, message) }

// Transport — dial, TLS, or codes.Unavailable.
func Transport(message string) *Error { return newError(CodeTransport, message) }

// Timeout — a deadline of this package's own (dial, reflection, unary) expired.
func Timeout(message string) *Error { return newError(CodeTimeout, message) }

// Cancelled — the call's context ended (the Stop button, or a caller-supplied deadline).
func Cancelled(message string) *Error { return newError(CodeCancelled, message) }
