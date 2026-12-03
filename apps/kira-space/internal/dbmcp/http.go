package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"net"
	"net/http"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mcpauth"
	"github.com/modelcontextprotocol/go-sdk/auth"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// closeHTTPGraceTimeout bounds Shutdown, which blocks until every handler returns and would hang app quit on a handler
// parked in ApprovalBroker.Request; stopLocked abandons first, so this is the hard backstop.
const closeHTTPGraceTimeout = 5 * time.Second

// mcpPath is the endpoint path every `claude mcp add --transport http` example ends in.
const mcpPath = "/mcp"

type httpState struct {
	listener net.Listener
	http     *http.Server
}

type requestContextKeyType struct{}

var requestContextKey requestContextKeyType

// withRequestContext stores the request context for tool handlers: go-sdk v1.8.0 detaches the handler context from the
// request, and a client cancel arrives on a separate stateless POST, so a disconnect would never reach the handler.
func withRequestContext(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		reqCtx := r.Context()
		origin := ApprovalOrigin{Client: clientFromUserAgent(r.UserAgent())}
		info := auth.TokenInfoFromContext(reqCtx)
		if id, ok := sessionOf(info); ok {
			origin.SessionID, origin.TaskID, origin.StepID, origin.RunID, origin.Cwd = id.SessionID, id.TaskID, id.StepID, id.RunID, id.Cwd
			if sctx, ok := info.Extra[sessionCtxKey].(context.Context); ok {
				// A revoked session token ends its calls in flight.
				var cancel context.CancelFunc
				reqCtx, cancel = context.WithCancel(reqCtx)
				defer cancel()
				defer context.AfterFunc(sctx, cancel)()
			}
		}
		ctx := context.WithValue(reqCtx, requestContextKey, reqCtx)
		ctx = context.WithValue(ctx, originContextKey, origin)
		next.ServeHTTP(w, r.WithContext(ctx))
	})
}

type originContextKeyType struct{}

var originContextKey originContextKeyType

// originFrom is the caller identity withRequestContext stored; zero outside an HTTP request.
func originFrom(ctx context.Context) ApprovalOrigin {
	o, _ := ctx.Value(originContextKey).(ApprovalOrigin)
	return o
}

const maxClientBytes = 64

// clientFromUserAgent turns "claude-code/2.1.318 (cli)" into "Claude Code 2.1.318": the first
// product token only, printable ASCII, at most 64 bytes.
func clientFromUserAgent(ua string) string {
	product, _, _ := strings.Cut(strings.TrimSpace(ua), " ")
	name, version, _ := strings.Cut(product, "/")
	if name == "claude-code" {
		name = "Claude Code"
	}
	out := strings.TrimSpace(name + " " + version)
	var b strings.Builder
	for _, r := range out {
		if r < 0x20 || r > 0x7e {
			continue
		}
		b.WriteRune(r)
	}
	out = b.String()
	if len(out) > maxClientBytes {
		out = out[:maxClientBytes]
	}
	return out
}

// maxRequestBytes caps one MCP request body: tools send kilobytes, a run_query script a little more.
const maxRequestBytes = 8 << 20

func limitBody(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, maxRequestBytes)
		next.ServeHTTP(w, r)
	})
}

// bindRequestCancellation returns ctx cancelled when the HTTP request stored by
// withRequestContext ends (client gone). Without a stored request context it is a plain child.
func bindRequestCancellation(ctx context.Context) (context.Context, context.CancelFunc) {
	ctx, cancel := context.WithCancel(ctx)
	if reqCtx, ok := ctx.Value(requestContextKey).(context.Context); ok {
		stop := context.AfterFunc(reqCtx, cancel)
		return ctx, func() { stop(); cancel() }
	}
	return ctx, cancel
}

// bindHTTP binds loopback only on DefaultPort and refuses a conflict rather than falling back to an
// ephemeral port: existing registrations name DefaultPort, so a fallback could send Claude Code's live
// bearer token to another local uid's listener.
func (s *Server) bindHTTP() error {
	port := DefaultPort
	switch p := s.cfg.Port; {
	case p == EphemeralPort:
		port = 0
	case p > 0:
		port = p
	}
	ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", port))
	if err != nil {
		return fmt.Errorf("dbmcp: bind 127.0.0.1:%d: %w (another process is using this port — free it and try again)", port, err)
	}

	handler := mcp.NewStreamableHTTPHandler(func(r *http.Request) *mcp.Server {
		id, _ := sessionOf(auth.TokenInfoFromContext(r.Context()))
		return s.serverFor(id.Scope)
	}, &mcp.StreamableHTTPOptions{
		Stateless: true,
		// Only takes effect for protocol >= 2026-07-28; older clients rely on requestContextKey.
		PropagateRequestCancellation: true,
	})

	verifier := s.tokenVerifier()
	protected := auth.RequireBearerToken(verifier, &auth.RequireBearerTokenOptions{
		// mcpauth.Check tests expiry itself with an actionable OutcomeExpired message; the SDK's check would see a zero
		// TokenInfo.Expiration (see tokenVerifier) and emit a flat "token missing expiration" body, so it stays opted out.
		AllowMissingExpiration: true,
	})(withRequestContext(limitBody(handler)))

	// go-sdk applies DNS-rebinding protection by default but not cross-origin protection unless the caller wraps the
	// handler: a browser tab on another origin must not reach a loopback listener.
	mux := http.NewServeMux()
	mux.Handle(mcpPath, http.NewCrossOriginProtection().Handler(protected))

	s.listener = ln
	s.http = &http.Server{
		Handler: mux,
		// ReadHeaderTimeout bounds a slowloris client; IdleTimeout reclaims a connection that never sends a second request.
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}
	return nil
}

// tokenVerifier reads the current record under s.tokenMu on every request, so a Regenerate mid-flight is picked up by the next one.
func (s *Server) tokenVerifier() auth.TokenVerifier {
	if s.cfg.Sessions != nil {
		return s.cfg.Sessions.verifier()
	}
	return mcpauth.TokenVerifier("kira-studio", func() mcpauth.Record {
		s.tokenMu.RLock()
		defer s.tokenMu.RUnlock()
		return s.token
	})
}

// Port returns the bound port: DefaultPort unless Config.Port overrides it (bindHTTP never falls back).
func (s *Server) Port() int {
	return s.listener.Addr().(*net.TCPAddr).Port
}

// URL returns this instance's own MCP endpoint, e.g. "http://127.0.0.1:8766/mcp".
func (s *Server) URL() string {
	return fmt.Sprintf("http://127.0.0.1:%d%s", s.Port(), mcpPath)
}

// Serve blocks accepting connections on the bound listener until Close or a listener failure; bridge/dbmcp.go runs it in a goroutine.
func (s *Server) Serve() error {
	err := s.http.Serve(s.listener)
	if err != nil && errors.Is(err, http.ErrServerClosed) {
		return nil
	}
	return err
}

func (s *Server) closeHTTP() error {
	if s.http == nil {
		return nil
	}
	ctx, cancel := context.WithTimeout(context.Background(), closeHTTPGraceTimeout)
	defer cancel()
	if err := s.http.Shutdown(ctx); err != nil {
		// Shutdown's deadline lapsed or it failed: Close never blocks on an in-flight handler, so it drops open connections
		// rather than hang app quit.
		_ = s.http.Close()
		return err
	}
	return nil
}
