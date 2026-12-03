package grpcclient

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"regexp"
	"strings"
	"time"

	"google.golang.org/grpc"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/metadata"
	"google.golang.org/grpc/status"
	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/reflect/protoreflect"
	"google.golang.org/protobuf/types/dynamicpb"
)

// maxRecvMsgSize is this app's own 16 MiB bound; exceeding it reports codes.ResourceExhausted.
const maxRecvMsgSize = 16 * 1024 * 1024

// maxStoredMessages equals repos/grpc_history.go's maxGrpcStoredMessages (storage sits above, no
// import); MessageCount and MessageBytes keep true totals.
const maxStoredMessages = 100

// CallRequest carries everything resolved for Unary/ServerStream: target, TLS, descriptor Source,
// method path, JSON and metadata.
type CallRequest struct {
	Target     string
	TLS        TLSConfig
	Source     Source
	FullMethod string // "/pkg.Service/Method"

	MessageJSON string
	Metadata    []MetaPair

	// Timeout bounds a unary call with E_TIMEOUT, zero meaning none; a server stream is unbounded
	// until Stop.
	Timeout time.Duration
}

func grpcPath(m protoreflect.MethodDescriptor) string {
	svc := m.Parent().(protoreflect.ServiceDescriptor)
	return "/" + string(svc.FullName()) + "/" + string(m.Name())
}

func unmarshalRequestJSON(js string, msg *dynamicpb.Message) error {
	if strings.TrimSpace(js) == "" {
		js = "{}"
	}
	// Unknown-field rejection stays on for the request, so a typo errors with its own line:col.
	if err := (protojson.UnmarshalOptions{}).Unmarshal([]byte(js), msg); err != nil {
		return BadRequest(sanitizeUnmarshalError(err))
	}
	return nil
}

// protojsonSyntaxErrorPos extracts the "(line N:M)" position, the only safe part of a syntax error.
var protojsonSyntaxErrorPos = regexp.MustCompile(`\(line \d+:\d+\)`)

// sanitizeUnmarshalError keeps only the line:col of a syntax error: it quotes the input token, and
// a secret with a raw quote would reach the UI past maskGrpcError.
func sanitizeUnmarshalError(err error) string {
	msg := err.Error()
	if !strings.Contains(msg, "syntax error") {
		return msg
	}
	if pos := protojsonSyntaxErrorPos.FindString(msg); pos != "" {
		return "request JSON is invalid after variable substitution " + pos
	}
	return "request JSON is invalid after variable substitution"
}

func marshalResponseJSON(msg *dynamicpb.Message) (string, error) {
	// DiscardUnknown is on for the response so a newer server schema stays readable;
	// EmitUnpopulated shows proto3 zero scalars.
	b, err := (protojson.MarshalOptions{EmitUnpopulated: true}).Marshal(msg)
	if err != nil {
		return "", err
	}
	return compactJSON(b)
}

// compactJSON strips protojson's per-build random whitespace so a message renders the same.
func compactJSON(b []byte) (string, error) {
	var out bytes.Buffer
	if err := json.Compact(&out, b); err != nil {
		return "", err
	}
	return out.String(), nil
}

// terminalOutcome is nil for OK, else a *Error for a call that could not be made; mapGrpcError
// splits those by text.
func terminalOutcome(ctx context.Context, err error) (code codes.Code, message string, asError *Error) {
	if err == nil {
		return codes.OK, "", nil
	}
	st := status.Convert(err)
	code, message = st.Code(), st.Message()
	if ctx.Err() != nil && (code == codes.Canceled || code == codes.DeadlineExceeded) {
		return code, message, Cancelled(message)
	}
	if code == codes.Unavailable {
		return code, message, Transport(message)
	}
	return code, message, nil
}

func Unary(ctx context.Context, req CallRequest) (CallResult, error) {
	method, err := resolveMethod(ctx, req.Source, req.FullMethod)
	if err != nil {
		return CallResult{}, err
	}
	if method.IsStreamingClient() || method.IsStreamingServer() {
		return CallResult{}, BadRequest(req.FullMethod + " is a streaming method, not unary")
	}

	// The deadline covers the connect wait too.
	timeout := req.Timeout
	deadlineCtx, cancelCall := ctx, context.CancelFunc(func() {})
	if timeout > 0 {
		deadlineCtx, cancelCall = context.WithTimeout(ctx, timeout)
	}
	defer cancelCall()

	conn, err := dialConn(deadlineCtx, req.Target, req.TLS)
	if err != nil {
		if ctx.Err() == nil && callDeadlineExpired(deadlineCtx) {
			return CallResult{}, Timeout(fmt.Sprintf("no response from %s within %s", req.Target, timeout))
		}
		return CallResult{}, err
	}
	defer conn.Close()

	callCtx, err := withMetadata(deadlineCtx, req.Metadata)
	if err != nil {
		return CallResult{}, err
	}

	in := dynamicpb.NewMessage(method.Input())
	if err := unmarshalRequestJSON(req.MessageJSON, in); err != nil {
		return CallResult{}, err
	}
	out := dynamicpb.NewMessage(method.Output())

	var header, trailer metadata.MD
	start := time.Now()
	callErr := conn.Invoke(callCtx, grpcPath(method), in, out,
		grpc.Header(&header), grpc.Trailer(&trailer), grpc.MaxCallRecvMsgSize(maxRecvMsgSize))
	elapsed := time.Since(start)

	if callErr != nil && ctx.Err() == nil && callDeadlineExpired(callCtx) {
		return CallResult{}, Timeout(fmt.Sprintf("no response from %s within %s", req.Target, timeout))
	}
	code, message, asError := terminalOutcome(callCtx, callErr)
	if asError != nil {
		return CallResult{}, asError
	}

	result := CallResult{
		Code: int32(code), CodeName: code.String(), StatusMessage: message,
		ElapsedMs: elapsed.Milliseconds(),
		Header:    mdToPairs(header), Trailer: mdToPairs(trailer),
	}
	if code == codes.OK {
		js, err := marshalResponseJSON(out)
		if err != nil {
			return CallResult{}, SchemaError("could not render the response: " + err.Error())
		}
		wire := proto.Size(out)
		result.Messages = []Message{{Seq: 0, JSON: js, WireBytes: wire, OffsetMs: elapsed.Milliseconds()}}
		result.MessageCount = 1
		result.MessageBytes = wire
	}
	return result, nil
}

func callDeadlineExpired(ctx context.Context) bool {
	if errors.Is(ctx.Err(), context.DeadlineExceeded) {
		return true
	}
	d, ok := ctx.Deadline()
	return ok && !time.Now().Before(d)
}

// ServerStream delivers each message through onMessage until ctx cancels (Stop) at the next
// RecvMsg; *Error.Partial has true counts.
func ServerStream(ctx context.Context, req CallRequest, onMessage func(Message)) (CallResult, error) {
	method, err := resolveMethod(ctx, req.Source, req.FullMethod)
	if err != nil {
		return CallResult{}, err
	}
	if !method.IsStreamingServer() || method.IsStreamingClient() {
		return CallResult{}, BadRequest(req.FullMethod + " is not a server-streaming method")
	}

	conn, stream, callCtx, err := openStream(ctx, req, method)
	if conn != nil {
		defer conn.Close()
	}
	if err != nil {
		return CallResult{}, err
	}

	return recvLoop(callCtx, stream, method, onMessage)
}

// openStream dials, sends metadata and request, half-closes; conn returns whenever dial succeeded,
// so one deferred Close covers every failure.
func openStream(ctx context.Context, req CallRequest, method protoreflect.MethodDescriptor) (conn *grpc.ClientConn, stream grpc.ClientStream, callCtx context.Context, err error) {
	conn, err = dialConn(ctx, req.Target, req.TLS)
	if err != nil {
		return nil, nil, nil, err
	}

	callCtx, err = withMetadata(ctx, req.Metadata)
	if err != nil {
		return conn, nil, nil, err
	}

	in := dynamicpb.NewMessage(method.Input())
	if err = unmarshalRequestJSON(req.MessageJSON, in); err != nil {
		return conn, nil, nil, err
	}

	desc := &grpc.StreamDesc{StreamName: string(method.Name()), ServerStreams: true}
	stream, err = conn.NewStream(callCtx, desc, grpcPath(method), grpc.MaxCallRecvMsgSize(maxRecvMsgSize))
	if err != nil {
		_, _, asError := terminalOutcome(callCtx, err)
		if asError != nil {
			return conn, nil, callCtx, asError
		}
		return conn, nil, callCtx, Transport(err.Error())
	}
	if err = stream.SendMsg(in); err != nil {
		_, _, asError := terminalOutcome(callCtx, err)
		if asError != nil {
			return conn, nil, callCtx, asError
		}
		return conn, nil, callCtx, Transport(err.Error())
	}
	if err = stream.CloseSend(); err != nil {
		_, _, asError := terminalOutcome(callCtx, err)
		if asError != nil {
			return conn, nil, callCtx, asError
		}
		return conn, nil, callCtx, Transport(err.Error())
	}
	return conn, stream, callCtx, nil
}

// recvLoop delivers messages and accumulates counts on every return path, so *Error.Partial or the
// CallResult carries true counts.
func recvLoop(callCtx context.Context, stream grpc.ClientStream, method protoreflect.MethodDescriptor, onMessage func(Message)) (CallResult, error) {
	start := time.Now()
	var count, totalBytes int
	var header metadata.MD
	messages := make([]Message, 0, maxStoredMessages)
	for {
		out := dynamicpb.NewMessage(method.Output())
		recvErr := stream.RecvMsg(out)
		if recvErr == io.EOF {
			break
		}
		if recvErr != nil {
			elapsed := time.Since(start)
			if header == nil {
				header, _ = stream.Header()
			}
			partial := CallResult{
				ElapsedMs: elapsed.Milliseconds(), Header: mdToPairs(header),
				Trailer: mdToPairs(stream.Trailer()), MessageCount: count, MessageBytes: totalBytes,
				Messages: messages,
			}
			code, message, asError := terminalOutcome(callCtx, recvErr)
			partial.Code, partial.CodeName, partial.StatusMessage = int32(code), code.String(), message
			if asError != nil {
				asError.Partial = &partial
				return CallResult{}, asError
			}
			return partial, nil
		}

		if header == nil {
			header, _ = stream.Header()
		}
		js, err := marshalResponseJSON(out)
		if err != nil {
			return CallResult{}, SchemaError("could not render a stream message: " + err.Error())
		}
		wire := proto.Size(out)
		msg := Message{Seq: count, JSON: js, WireBytes: wire, OffsetMs: time.Since(start).Milliseconds()}
		count++
		totalBytes += wire
		if len(messages) < maxStoredMessages {
			messages = append(messages, msg)
		}
		if onMessage != nil {
			onMessage(msg)
		}
	}

	elapsed := time.Since(start)
	if header == nil {
		header, _ = stream.Header()
	}
	return CallResult{
		Code: int32(codes.OK), CodeName: codes.OK.String(),
		ElapsedMs: elapsed.Milliseconds(), Header: mdToPairs(header), Trailer: mdToPairs(stream.Trailer()),
		MessageCount: count, MessageBytes: totalBytes, Messages: messages,
	}, nil
}
