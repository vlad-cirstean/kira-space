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

type reflectKind int

const (
	byFileContainingSymbol reflectKind = iota
	byFilename
)

// fetchWith runs one reflection round trip for both transports.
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

// listServicesWith runs one ListServices round trip for both transports.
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

// reflectionTransport lets linking be written once over the v1 and v1alpha protocols.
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

// ---- v1alpha (fallback on codes.Unimplemented from v1, as grpcreflect.NewClientAuto does) ----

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

// defaultReflectionTimeout bounds a whole resolution, as Describe bypasses RunOp/Stop; a var for
// tests.
var defaultReflectionTimeout = 15 * time.Second

// resolveReflection fetches every service's file descriptors into a private registry, recursing for
// unvolunteered dependencies.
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
			return nil, SchemaError("This server does not expose gRPC reflection. Supply a .proto file instead.")
		}
		if isTransportGlitch(err) {
			// The glitch retry already ran; name what happened, as a bare "EOF" is illegible.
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

// reflectionFailure names a deadline expiry E_TIMEOUT, else a transport error; gRPC's deadline can
// fire before ctx.Err().
func reflectionFailure(ctx context.Context, target string, err error) *Error {
	if errors.Is(ctx.Err(), context.DeadlineExceeded) || status.Code(err) == codes.DeadlineExceeded {
		return Timeout(fmt.Sprintf("no reflection answer from %s within %s", target, defaultReflectionTimeout))
	}
	return Transport(err.Error())
}

// linker links one file's dependency closure into reg.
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
		// A server controls its descriptors, so reject a cyclic import rather than overflow the
		// stack (fatal).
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
		// Private registry, never GlobalFiles, so a duplicate errors instead of panicking.
		return fmt.Errorf("registering %s: %w", path, err)
	}
	l.linked[path] = true
	return nil
}

// negotiateAndListServices tries v1, then v1alpha on Unimplemented; the service list returns with
// the transport.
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

// firstRPCGlitchRetries bounds retryOnTransportGlitch: the first reflection RPC races the dial; 4
// retries gave 0 failures in 1000 runs (4/500 without).
const firstRPCGlitchRetries = 4

// firstRPCGlitchDelay lets transport goroutines schedule under contention; an immediate retry did
// not help.
const firstRPCGlitchDelay = 50 * time.Millisecond

// retryOnTransportGlitch retries only a bare transport failure grpc-go's HTTP/2 occasionally yields
// on a fresh connection; never Unimplemented or other statuses.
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

// isTransportGlitch reports a failure with no gRPC status; status.Code maps plain io.EOF to
// Unknown.
func isTransportGlitch(err error) bool {
	return status.Code(err) == codes.Unknown
}

// absorb stores each returned FileDescriptorProto by path; one response often bundles dependencies.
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
