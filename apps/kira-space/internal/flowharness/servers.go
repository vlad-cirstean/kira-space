package flowharness

import (
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/servers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/grpcclient"
)

type (
	Request = servers.Request
	Call    = servers.Call
)

var (
	caOnce sync.Once
	caVal  *servers.CA
	caErr  error
)

func sharedCA(t testing.TB) *servers.CA {
	t.Helper()
	caOnce.Do(func() { caVal, caErr = servers.NewCA() })
	if caErr != nil {
		t.Fatalf("mint test CA: %v", caErr)
	}
	return caVal
}

// CAFile writes the test CA certificate to a temp file and returns its path.
func CAFile(t testing.TB) string {
	t.Helper()
	path, err := sharedCA(t).WriteFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	return path
}

// HTTPServer is a real plain-HTTP server on a free loopback port; AltURL reaches it as localhost.
type HTTPServer = servers.HTTPServer

func HTTP(t testing.TB) *HTTPServer {
	t.Helper()
	s, err := servers.StartHTTP()
	if err != nil {
		t.Fatalf("start http server: %v", err)
	}
	t.Cleanup(s.Close)
	return s
}

type HTTPSServer struct {
	*HTTPServer
	CAFile string
}

// HTTPS starts a TLS server with the same routes as HTTP; sans replace the default 127.0.0.1 and
// localhost.
func HTTPS(t testing.TB, sans ...string) *HTTPSServer {
	t.Helper()
	s, err := servers.StartHTTPS(sharedCA(t), sans...)
	if err != nil {
		t.Fatalf("start https server: %v", err)
	}
	t.Cleanup(s.Close)
	return &HTTPSServer{HTTPServer: s, CAFile: CAFile(t)}
}

// GRPCServer is a real gRPC server over kira.flow.v1.Flow with reflection.
type GRPCServer struct {
	*servers.GRPCServer
	ProtoDir string
	CAFile   string
}

// GRPCOpt tweaks GRPC.
type GRPCOpt func(*servers.GRPCOptions)

func WithGRPCTLS(t testing.TB, sans ...string) GRPCOpt {
	return func(o *servers.GRPCOptions) { o.CA, o.SANs = sharedCA(t), sans }
}

func WithRequiredMetadata(key, value string) GRPCOpt {
	return func(o *servers.GRPCOptions) {
		if o.RequireMetadata == nil {
			o.RequireMetadata = map[string]string{}
		}
		o.RequireMetadata[key] = value
	}
}

func WithExtraMethod() GRPCOpt { return func(o *servers.GRPCOptions) { o.ExtraMethod = true } }

func WithGRPCAddr(addr string) GRPCOpt { return func(o *servers.GRPCOptions) { o.Addr = addr } }

func GRPC(t testing.TB, opts ...GRPCOpt) *GRPCServer {
	t.Helper()
	var o servers.GRPCOptions
	for _, opt := range opts {
		opt(&o)
	}
	s, err := servers.StartGRPC(o)
	if err != nil {
		t.Fatalf("start grpc server: %v", err)
	}
	t.Cleanup(s.Close)
	dir, err := servers.WriteProtoDir(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	g := &GRPCServer{GRPCServer: s, ProtoDir: dir}
	if o.CA != nil {
		g.CAFile = CAFile(t)
	}
	return g
}

func Silent(t testing.TB) string {
	t.Helper()
	addr, _ := SilentAccepting(t)
	return addr
}

func SilentAccepting(t testing.TB) (string, <-chan struct{}) {
	t.Helper()
	s, err := servers.StartSilent()
	if err != nil {
		t.Fatalf("start silent server: %v", err)
	}
	t.Cleanup(s.Close)
	// Descriptor cache keys on target; a reused port would serve a closed server's schema.
	grpcclient.InvalidateCache(grpcclient.Source{Mode: grpcclient.SourceReflection, Target: s.Addr})
	return s.Addr, s.Accepted
}
