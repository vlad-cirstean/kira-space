package dbmcp

import (
	"context"
	"fmt"
	"net/http"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mcpauth"
	"github.com/kirathecat/kira-studio/internal/mcphttp"
	"github.com/modelcontextprotocol/go-sdk/auth"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

type requestContextKeyType struct{}

var requestContextKey requestContextKeyType

// go-sdk v1.8.0 detaches the handler ctx, so store the request's to see client cancels.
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

// clientFromUserAgent turns "claude-code/2.1.318 (cli)" into "Claude Code 2.1.318" (64 bytes max).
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

// bindRequestCancellation returns ctx cancelled when the stored HTTP request ends; else a plain
// child.
func bindRequestCancellation(ctx context.Context) (context.Context, context.CancelFunc) {
	ctx, cancel := context.WithCancel(ctx)
	if reqCtx, ok := ctx.Value(requestContextKey).(context.Context); ok {
		stop := context.AfterFunc(reqCtx, cancel)
		return ctx, func() { stop(); cancel() }
	}
	return ctx, cancel
}

// bindHTTP never falls back to another port, which could send the bearer token to another uid.
func (s *Server) bindHTTP() error {
	port := DefaultPort
	switch p := s.cfg.Port; {
	case p == EphemeralPort:
		port = 0
	case p > 0:
		port = p
	}
	h, err := mcphttp.Listen(mcphttp.Options{
		Port: port,
		Server: func(r *http.Request) *mcp.Server {
			id, _ := sessionOf(auth.TokenInfoFromContext(r.Context()))
			return s.serverFor(id.Scope)
		},
		Verify: s.tokenVerifier(),
		// Opted out: mcpauth.Check tests expiry itself with an actionable message.
		AllowMissingExpiration: true,
		// Only takes effect for protocol >= 2026-07-28; older clients rely on requestContextKey.
		PropagateRequestCancellation: true,
		Wrap:                         withRequestContext,
	})
	if err != nil {
		return fmt.Errorf("dbmcp: bind 127.0.0.1:%d: %w (another process is using this port — free it and try again)", port, err)
	}
	s.httpSrv = h
	return nil
}

// tokenVerifier reads the record under s.tokenMu per request, so Regenerate applies at once.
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

// Port returns the bound port: DefaultPort unless Config.Port overrides it.
func (s *Server) Port() int { return s.httpSrv.Port() }

// URL returns this instance's MCP endpoint.
func (s *Server) URL() string { return s.httpSrv.URL() }

// Serve accepts connections until Close or listener failure; bridge/dbmcp.go runs it in a
// goroutine.
func (s *Server) Serve() error { return s.httpSrv.Serve() }
