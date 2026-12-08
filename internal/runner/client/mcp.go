package client

import (
	"context"
	"errors"
	"fmt"
	"net"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// MCPEnv asks where agents reach the daemon's MCP proxy.
func (c *Conn) MCPEnv(ctx context.Context) (*proto.MCPEnvReply, error) {
	m, err := c.call(ctx, func(req uint) proto.Message { return &proto.MCPEnv{Req: req} })
	if err != nil {
		return nil, err
	}
	return m.(*proto.MCPEnvReply), nil
}

// MCPEnv asks where agents reach the daemon's MCP proxy.
func (c *Client) MCPEnv(ctx context.Context) (env *proto.MCPEnvReply, err error) {
	err = c.onLink(ctx, func(conn *Conn) (e error) { env, e = conn.MCPEnv(ctx); return })
	return env, err
}

// mcpConnect bounds the dial to the desktop's own MCP listener.
const mcpConnect = 5 * time.Second

// ServeMCP answers an MCPDial the runner opened to this desktop: it connects to addr, the desktop's
// own listener for m.Which (a loopback host:port, "" when that server is not running), and relays
// bytes until either side ends. st is closed by the caller.
func ServeMCP(ctx context.Context, st pack.HalfCloser, addr string) error {
	if addr == "" {
		err := errors.New("mcp: the desktop server is not running")
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeUnavailable, Message: err.Error()})
		return err
	}
	d := net.Dialer{Timeout: mcpConnect}
	conn, err := d.DialContext(ctx, "tcp", addr)
	if err != nil {
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeUnavailable, Message: err.Error()})
		return fmt.Errorf("mcp: %w", err)
	}
	defer conn.Close()
	if err := proto.WriteFrame(st, &proto.MCPReady{}); err != nil {
		return err
	}
	return pack.Relay(ctx, st, conn.(*net.TCPConn), packGrace)
}
