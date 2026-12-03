package grpcclient

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"google.golang.org/grpc"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/reflection/grpc_reflection_v1"
	"google.golang.org/grpc/reflection/grpc_reflection_v1alpha"
	"google.golang.org/grpc/status"
	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/reflect/protodesc"
	"google.golang.org/protobuf/reflect/protoregistry"
	"google.golang.org/protobuf/types/descriptorpb"
)

// reflectKind is which of ServerReflectionRequest's two file-locating variants a fetch uses.
type reflectKind int

const (
	byFileContainingSymbol reflectKind = iota
	byFilename
)

// fetchWith runs one reflection request/response round trip (send, receive, then the server's error or the
// file descriptor bytes), shared by v1Transport.fetch and v1AlphaTransport.fetch. getError reports an
// ErrorResponse; getFiles extracts the FileDescriptorProto bytes (nil if neither).
func fetchWith[Req, Resp any](
	send func(Req) error, recv func() (Resp, error), req Req,
	getError func(Resp) (code int32, msg string, ok bool),
	getFiles func(Resp) [][]byte,
) ([][]byte, error) {
	if err := send(req); err != nil {
		return nil, err
	}
	resp, err := recv()
	if err != nil {
		return nil, err
	}
	if code, msg, ok := getError(resp); ok {
		return nil, status.Error(codes.Code(code), msg)
	}
	files := getFiles(resp)
	if files == nil {
		return nil, fmt.Errorf("grpcclient: reflection: unexpected response")
	}
	return files, nil
}

// listServicesWith runs one ListServices round trip, shared by both transports (v1alpha needs a type
// conversion). getError reports an ErrorResponse; getServices converts the service list to v1's
// ServiceResponse (nil if neither).
func listServicesWith[Req, Resp any](
	send func(Req) error, recv func() (Resp, error), req Req,
	getError func(Resp) (code int32, msg string, ok bool),
	getServices func(Resp) []*grpc_reflection_v1.ServiceResponse,
) ([]string, error) {
	if err := send(req); err != nil {
		return nil, err
	}
	resp, err := recv()
	if err != nil {
		return nil, err
	}
	if code, msg, ok := getError(resp); ok {
		return nil, status.Error(codes.Code(code), msg)
	}
	services := getServices(resp)
	if services == nil {
		return nil, fmt.Errorf("grpcclient: reflection: unexpected response to ListServices")
	}
	return filterServiceNames(services), nil
}

// reflectionTransport is the one seam between the version-negotiation this file does (v1, falling
// back to v1alpha on codes.Unimplemented) and the recursive dependency-linking algorithm
// resolveViaTransport runs — v1 and v1alpha are structurally identical wire protocols with two
// distinct generated Go packages, so this interface is what lets that algorithm be written once.
type reflectionTransport interface {
	listServices() ([]string, error)
	fetch(kind reflectKind, value string) ([][]byte, error)
}

// ---- v1 ----

type v1Transport struct {
	stream grpc_reflection_v1.ServerReflection_ServerReflectionInfoClient
}

func newV1Transport(ctx context.Context, conn *grpc.ClientConn) (*v1Transport, error) {
	stream, err := grpc_reflection_v1.NewServerReflectionClient(conn).ServerReflectionInfo(ctx)
	if err != nil {
		return nil, err
	}
	return &v1Transport{stream: stream}, nil
}

func (t *v1Transport) listServices() ([]string, error) {
	req := &grpc_reflection_v1.ServerReflectionRequest{
		MessageRequest: &grpc_reflection_v1.ServerReflectionRequest_ListServices{ListServices: "*"},
	}
	return listServicesWith(t.stream.Send, t.stream.Recv, req,
		func(resp *grpc_reflection_v1.ServerReflectionResponse) (int32, string, bool) {
			if e := resp.GetErrorResponse(); e != nil {
				return e.GetErrorCode(), e.GetErrorMessage(), true
			}
			return 0, "", false
		},
		func(resp *grpc_reflection_v1.ServerReflectionResponse) []*grpc_reflection_v1.ServiceResponse {
			list := resp.GetListServicesResponse()
			if list == nil {
				return nil
			}
			return list.GetService()
		},
	)
}

func (t *v1Transport) fetch(kind reflectKind, value string) ([][]byte, error) {
	req := &grpc_reflection_v1.ServerReflectionRequest{}
	switch kind {
	case byFileContainingSymbol:
		req.MessageRequest = &grpc_reflection_v1.ServerReflectionRequest_FileContainingSymbol{FileContainingSymbol: value}
	case byFilename:
		req.MessageRequest = &grpc_reflection_v1.ServerReflectionRequest_FileByFilename{FileByFilename: value}
	}
	return fetchWith(t.stream.Send, t.stream.Recv, req,
		func(resp *grpc_reflection_v1.ServerReflectionResponse) (int32, string, bool) {
			if e := resp.GetErrorResponse(); e != nil {
				return e.GetErrorCode(), e.GetErrorMessage(), true
			}
			return 0, "", false
		},
		func(resp *grpc_reflection_v1.ServerReflectionResponse) [][]byte {
			fd := resp.GetFileDescriptorResponse()
			if fd == nil {
				return nil
			}
			return fd.GetFileDescriptorProto()
		},
	)
}

// ---- v1alpha (fallback, on codes.Unimplemented from v1 — the same negotiation
// grpcreflect.NewClientAuto performs, F2) ----

type v1AlphaTransport struct {
	stream grpc_reflection_v1alpha.ServerReflection_ServerReflectionInfoClient
}

func newV1AlphaTransport(ctx context.Context, conn *grpc.ClientConn) (*v1AlphaTransport, error) {
	stream, err := grpc_reflection_v1alpha.NewServerReflectionClient(conn).ServerReflectionInfo(ctx)
	if err != nil {
		return nil, err
	}
	return &v1AlphaTransport{stream: stream}, nil
}

func (t *v1AlphaTransport) listServices() ([]string, error) {
	req := &grpc_reflection_v1alpha.ServerReflectionRequest{
		MessageRequest: &grpc_reflection_v1alpha.ServerReflectionRequest_ListServices{ListServices: "*"},
	}
	return listServicesWith(t.stream.Send, t.stream.Recv, req,
		func(resp *grpc_reflection_v1alpha.ServerReflectionResponse) (int32, string, bool) {
			if e := resp.GetErrorResponse(); e != nil {
				return e.GetErrorCode(), e.GetErrorMessage(), true
			}
			return 0, "", false
		},
		func(resp *grpc_reflection_v1alpha.ServerReflectionResponse) []*grpc_reflection_v1.ServiceResponse {
			list := resp.GetListServicesResponse()
			if list == nil {
				return nil
			}
			names := make([]*grpc_reflection_v1.ServiceResponse, 0, len(list.GetService()))
			for _, s := range list.GetService() {
				names = append(names, &grpc_reflection_v1.ServiceResponse{Name: s.GetName()})
			}
			return names
		},
	)
}

func (t *v1AlphaTransport) fetch(kind reflectKind, value string) ([][]byte, error) {
	req := &grpc_reflection_v1alpha.ServerReflectionRequest{}
	switch kind {
	case byFileContainingSymbol:
		req.MessageRequest = &grpc_reflection_v1alpha.ServerReflectionRequest_FileContainingSymbol{FileContainingSymbol: value}
	case byFilename:
		req.MessageRequest = &grpc_reflection_v1alpha.ServerReflectionRequest_FileByFilename{FileByFilename: value}
	}
	return fetchWith(t.stream.Send, t.stream.Recv, req,
		func(resp *grpc_reflection_v1alpha.ServerReflectionResponse) (int32, string, bool) {
			if e := resp.GetErrorResponse(); e != nil {
				return e.GetErrorCode(), e.GetErrorMessage(), true
			}
			return 0, "", false
		},
		func(resp *grpc_reflection_v1alpha.ServerReflectionResponse) [][]byte {
			fd := resp.GetFileDescriptorResponse()
			if fd == nil {
				return nil
			}
			return fd.GetFileDescriptorProto()
		},
	)
}

// filterServiceNames drops the reflection service's own entries (grpc.reflection.v1.*,
// grpc.reflection.v1alpha.*) — showing gRPC's own bookkeeping service in a schema browser serves
// no purpose.
func filterServiceNames(services []*grpc_reflection_v1.ServiceResponse) []string {
	out := make([]string, 0, len(services))
	for _, s := range services {
		if strings.HasPrefix(s.GetName(), "grpc.reflection.") {
			continue
		}
		out = append(out, s.GetName())
	}
	return out
}

// defaultReflectionTimeout bounds a whole reflection resolution: Describe calls grpcclient.Describe
// directly, not through RunOp/Stop, so nothing else cancels a stream a server accepts and never answers
// (the goroutine, connection and UI spinner would hang forever). A var so reflect_test.go can lower it.
var defaultReflectionTimeout = 15 * time.Second

// resolveReflection is the reflection source: one ServerReflectionInfo bidi stream, ListServices,
// then FileContainingSymbol per service, linking every returned FileDescriptorProto into this
// Source's own private registry — recursing through FileByFilename for any dependency the
// server did not volunteer (grpc-go volunteers them, the protocol does not require it).
func resolveReflection(ctx context.Context, src Source) (*resolved, error) {
	if src.Target == "" {
		return nil, BadRequest("a target is required")
	}

	ctx, cancel := context.WithTimeout(ctx, defaultReflectionTimeout)
	defer cancel()

	conn, err := dialConn(ctx, src.Target, src.TLS)
	if err != nil {
		return nil, err
	}
	defer conn.Close()

	callCtx, err := withMetadata(ctx, src.Metadata)
	if err != nil {
		return nil, err
	}

	transport, mode, services, err := negotiateAndListServices(callCtx, conn)
	if err != nil {
		if status.Code(err) == codes.Unimplemented {
			// F11: distinguishable from every other failure by code alone — "This server does not
			// expose gRPC reflection" rather than an opaque "call failed".
			return nil, SchemaError("This server does not expose gRPC reflection. Supply a .proto file instead.")
		}
		if isTransportGlitch(err) {
			// retryOnTransportGlitch already retried this exact failure firstRPCGlitchRetries times
			// — surfacing the bare "EOF" negotiateAndListServices returns here is not legible on
			// its own, so name what actually happened instead.
			return nil, Transport("the reflection request ended the connection unexpectedly (" + err.Error() + ") after retrying")
		}
		return nil, reflectionFailure(ctx, src.Target, err)
	}

	l := &linker{
		transport:  transport,
		reg:        new(protoregistry.Files),
		known:      map[string]*descriptorpb.FileDescriptorProto{},
		linked:     map[string]bool{},
		inProgress: map[string]bool{},
	}

	for _, svc := range services {
		protos, err := transport.fetch(byFileContainingSymbol, svc)
		if err != nil {
			return nil, reflectionFailure(ctx, src.Target, err)
		}
		if err := absorb(l.known, protos); err != nil {
			return nil, SchemaError(err.Error())
		}
	}
	for path := range l.known {
		if err := l.link(path); err != nil {
			return nil, SchemaError(err.Error())
		}
	}

	return &resolved{files: l.reg, mode: mode}, nil
}

// reflectionFailure names a deadline expiry as E_TIMEOUT, with the target and the wait; any other
// failure stays a transport error. gRPC's own deadline timer can fire before ctx.Err() reports the
// expiry, so the stream's DeadlineExceeded status counts too.
func reflectionFailure(ctx context.Context, target string, err error) *Error {
	if errors.Is(ctx.Err(), context.DeadlineExceeded) || status.Code(err) == codes.DeadlineExceeded {
		return Timeout(fmt.Sprintf("no reflection answer from %s within %s", target, defaultReflectionTimeout))
	}
	return Transport(err.Error())
}

// linker resolves one file's own dependency closure into reg — resolveReflection's own recursive
// link step, a method rather than an inline closure so the recursion has a receiver to call
// through.
type linker struct {
	transport  reflectionTransport
	reg        *protoregistry.Files
	known      map[string]*descriptorpb.FileDescriptorProto
	linked     map[string]bool
	inProgress map[string]bool
	stack      []string
}

func (l *linker) link(path string) error {
	if l.linked[path] {
		return nil
	}
	if l.inProgress[path] {
		// A reflection server controls the descriptors it returns, so a cyclic import
		// (a.proto -> b.proto -> a.proto) is untrusted input, not a programming error. Reject
		// it explicitly instead of recursing forever into a Go stack overflow, which is fatal
		// and unrecoverable — it would kill the whole process, not just this request.
		cycle := append(append([]string{}, l.stack...), path)
		return fmt.Errorf("cyclic proto dependency: %s", strings.Join(cycle, " -> "))
	}
	l.inProgress[path] = true
	l.stack = append(l.stack, path)
	defer func() {
		delete(l.inProgress, path)
		l.stack = l.stack[:len(l.stack)-1]
	}()

	raw, ok := l.known[path]
	if !ok {
		protos, err := l.transport.fetch(byFilename, path)
		if err != nil {
			return err
		}
		if err := absorb(l.known, protos); err != nil {
			return err
		}
		raw, ok = l.known[path]
		if !ok {
			return fmt.Errorf("grpcclient: reflection: server did not return %s", path)
		}
	}
	for _, dep := range raw.GetDependency() {
		if err := l.link(dep); err != nil {
			return err
		}
	}
	fd, err := protodesc.NewFile(raw, l.reg)
	if err != nil {
		return fmt.Errorf("linking %s: %w", path, err)
	}
	if err := l.reg.RegisterFile(fd); err != nil {
		// F14: this is a private registry (never GlobalFiles), so a duplicate returns an
		// error rather than panicking.
		return fmt.Errorf("registering %s: %w", path, err)
	}
	l.linked[path] = true
	return nil
}

// negotiateAndListServices tries v1 first (open stream, ListServices) and falls back to v1alpha on
// codes.Unimplemented from either step, as grpcreflect.NewClientAuto does, without the dependency. The
// service list returns with the transport so the round trip is not repeated.
func negotiateAndListServices(ctx context.Context, conn *grpc.ClientConn) (reflectionTransport, string, []string, error) {
	v1, services, err := retryOnTransportGlitch(ctx, func() (*v1Transport, []string, error) {
		v1, err := newV1Transport(ctx, conn)
		if err != nil {
			return nil, nil, err
		}
		services, err := v1.listServices()
		return v1, services, err
	})
	if err == nil {
		return v1, "reflection-v1", services, nil
	}
	if status.Code(err) != codes.Unimplemented {
		return nil, "", nil, err
	}

	v1alpha, services, err := retryOnTransportGlitch(ctx, func() (*v1AlphaTransport, []string, error) {
		v1alpha, err := newV1AlphaTransport(ctx, conn)
		if err != nil {
			return nil, nil, err
		}
		services, err := v1alpha.listServices()
		return v1alpha, services, err
	})
	if err != nil {
		return nil, "", nil, err
	}
	return v1alpha, "reflection-v1alpha", services, nil
}

// firstRPCGlitchRetries bounds retryOnTransportGlitch on an early reflection round trip over a fresh
// connection. Instrumentation put the failure in the v1alpha round trip (v1's Unimplemented answered in
// under 1ms every time): the race is in whichever reflection RPC follows the dial, so both transports
// retry. 4 retries gave 0 failures in 1000 stressed runs (4/500 without).
const firstRPCGlitchRetries = 4

// firstRPCGlitchDelay is the pause before a retry, long enough for the connection's transport goroutines to
// be scheduled under worst observed contention (an all-cores stressor). An immediate retry did not lower
// the failure rate: scheduler starvation, not a race.
const firstRPCGlitchDelay = 50 * time.Millisecond

// retryOnTransportGlitch runs attempt up to firstRPCGlitchRetries+1 times, retrying only a bare transport
// failure (isTransportGlitch: io.EOF, reported as codes.Unknown), not a well-formed gRPC status. grpc-go's
// HTTP/2 transport occasionally ends an early stream on a fresh connection this way under scheduling
// pressure, though the connection is READY; dialConn builds one *grpc.ClientConn per call, so every
// resolveReflection call is exposed. Unimplemented (v1's normal fallback trigger, handled by the caller)
// and every other status are never retried, so real errors surface as-is.
func retryOnTransportGlitch[T any](ctx context.Context, attempt func() (T, []string, error)) (T, []string, error) {
	var zero T
	for i := 0; ; i++ {
		v, services, err := attempt()
		if err == nil {
			return v, services, nil
		}
		if status.Code(err) == codes.Unimplemented || !isTransportGlitch(err) || i >= firstRPCGlitchRetries {
			return zero, nil, err
		}
		select {
		case <-ctx.Done():
			return zero, nil, err
		case <-time.After(firstRPCGlitchDelay):
		}
	}
}

// isTransportGlitch reports whether err is a bare transport-level failure carrying no real gRPC
// status — codes.Unknown is what status.Code wraps a plain io.EOF (or similar) into — rather than
// a status some server actually chose to answer with.
func isTransportGlitch(err error) bool {
	return status.Code(err) == codes.Unknown
}

// absorb decodes every raw FileDescriptorProto byte blob a response carried and stores it by
// path — a single FileContainingSymbol response commonly bundles the transitive dependencies too
// ("deps fetched=2" from one response), so this is what makes them available to link() without
// a second round trip.
func absorb(known map[string]*descriptorpb.FileDescriptorProto, protos [][]byte) error {
	for _, b := range protos {
		var fd descriptorpb.FileDescriptorProto
		if err := proto.Unmarshal(b, &fd); err != nil {
			return fmt.Errorf("grpcclient: reflection: decoding FileDescriptorProto: %w", err)
		}
		known[fd.GetName()] = &fd
	}
	return nil
}
