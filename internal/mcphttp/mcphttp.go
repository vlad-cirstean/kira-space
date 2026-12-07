// Package mcphttp serves an MCP server over Streamable HTTP on loopback behind a bearer token.
package mcphttp

import (
	"context"
	"errors"
	"fmt"
	"net"
	"net/http"
	"time"

	"github.com/modelcontextprotocol/go-sdk/auth"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// Path is the MCP endpoint every `claude mcp add --transport http` example ends in.
const Path = "/mcp"

// MaxRequestBytes caps one request body for every Kira MCP server: tool calls send kilobytes, a
// run_query script a little more.
const MaxRequestBytes = 8 << 20

// shutdownGrace bounds Shutdown: a handler parked on a user approval would otherwise hang quit.
const shutdownGrace = 5 * time.Second

// Options configures Listen.
type Options struct {
	// Port is the loopback port; 0 asks the OS. A set port never falls back to another, which could
	// send the bearer token to another uid.
	Port int
	// Server picks the MCP server for a request; it runs behind the bearer check.
	Server func(*http.Request) *mcp.Server
	// Verify checks the bearer token.
	Verify auth.TokenVerifier
	// AllowMissingExpiration is for a verifier that tests expiry itself.
	AllowMissingExpiration bool
	// PropagateRequestCancellation only takes effect for protocol >= 2026-07-28; older clients need
	// the caller's own request-context plumbing (see Wrap).
	PropagateRequestCancellation bool
	// Wrap runs inside the bearer check, outside the body cap; nil is none.
	Wrap func(http.Handler) http.Handler
}

// Server is a bound, not yet serving, loopback MCP HTTP server.
type Server struct {
	ln  net.Listener
	srv *http.Server
}

// Listen binds 127.0.0.1:o.Port and builds the server; it does not serve. The error is
// net.Listen's, unwrapped: callers add their own context.
func Listen(o Options) (*Server, error) {
	ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", o.Port))
	if err != nil {
		return nil, err
	}
	var h http.Handler = mcp.NewStreamableHTTPHandler(o.Server, &mcp.StreamableHTTPOptions{
		Stateless:                    true,
		PropagateRequestCancellation: o.PropagateRequestCancellation,
	})
	h = limitBody(h)
	if o.Wrap != nil {
		h = o.Wrap(h)
	}
	h = auth.RequireBearerToken(o.Verify, &auth.RequireBearerTokenOptions{
		AllowMissingExpiration: o.AllowMissingExpiration,
	})(h)

	// go-sdk gives no cross-origin protection by default; a browser tab must not reach loopback.
	mux := http.NewServeMux()
	mux.Handle(Path, http.NewCrossOriginProtection().Handler(h))
	return &Server{ln: ln, srv: &http.Server{
		Handler: mux,
		// ReadHeaderTimeout bounds slowloris; IdleTimeout reclaims connections sending no second
		// request. WriteTimeout and ReadTimeout stay unset: Streamable HTTP holds long-lived
		// server-to-client streams.
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}}, nil
}

func limitBody(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, MaxRequestBytes)
		next.ServeHTTP(w, r)
	})
}

// Port is the bound port.
func (s *Server) Port() int {
	return s.ln.Addr().(*net.TCPAddr).Port
}

// URL is the MCP endpoint.
func (s *Server) URL() string {
	return fmt.Sprintf("http://127.0.0.1:%d%s", s.Port(), Path)
}

// Serve accepts connections until Shutdown or listener failure; http.ErrServerClosed is nil.
func (s *Server) Serve() error {
	if err := s.srv.Serve(s.ln); err != nil && !errors.Is(err, http.ErrServerClosed) {
		return err
	}
	return nil
}

// Shutdown drains for up to shutdownGrace, then drops open connections rather than hang app quit.
func (s *Server) Shutdown() error {
	ctx, cancel := context.WithTimeout(context.Background(), shutdownGrace)
	defer cancel()
	if err := s.srv.Shutdown(ctx); err != nil {
		_ = s.srv.Close()
		return err
	}
	return nil
}
