package wireapp

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// Clock is one of the backend's moved clocks: testseam.ClockScheduler, ClockTasks, ClockPhone or
// ClockAz. It has fakeclock's methods.
type Clock struct {
	app  *App
	name string
}

// Clock is the backend's clock of that name; a scheduler clock moves only with WithClock.
func (a *App) Clock(name string) *Clock { return &Clock{a, name} }

// Advance moves the clock d forward and fires what is then due.
func (c *Clock) Advance(d time.Duration) {
	c.app.t.Helper()
	args := testseam.ClockAdvanceArgs{Clock: c.name, Ms: d.Milliseconds()}
	if err := c.app.Test.ClockAdvance(context.Background(), args); err != nil {
		c.app.t.Fatalf("advance the %s clock: %v", c.name, err)
	}
}

// BlockUntil waits until at least n timers sleep on the clock or within passes; it reports which.
func (c *Clock) BlockUntil(n int, within time.Duration) bool {
	c.app.t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), within)
	defer cancel()
	err := c.app.Test.ClockWait(ctx, testseam.ClockWaitArgs{Clock: c.name, Waiters: n})
	switch {
	case err == nil:
		return true
	case errors.Is(ctx.Err(), context.DeadlineExceeded):
		return false
	}
	c.app.t.Fatalf("wait on the %s clock: %v", c.name, err)
	return false
}

type bearer string

func (b bearer) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+strings.TrimPrefix(string(b), "Bearer "))
	return http.DefaultTransport.RoundTrip(r)
}

// AgentTools is a client of the agent MCP server with grant's token, closed at the test's end.
func (a *App) AgentTools(grant testseam.Grant) *mcp.ClientSession {
	a.t.Helper()
	return a.tools(grant)
}

// DbTools is AgentTools for the database MCP server.
func (a *App) DbTools(grant testseam.Grant) *mcp.ClientSession {
	a.t.Helper()
	return a.tools(grant)
}

// DbToolsWithin is DbTools as an agent's own client that gives up on a request after limit. The
// caller judges the connect.
func (a *App) DbToolsWithin(grant testseam.Grant, limit time.Duration) (*mcp.ClientSession, error) {
	return a.connect(grant, limit)
}

func (a *App) tools(grant testseam.Grant) *mcp.ClientSession {
	a.t.Helper()
	// No client timeout: it would cut the event stream, and a held call ends with its own context.
	session, err := a.connect(grant, 0)
	if err != nil {
		a.t.Fatalf("connect %s: %v", grant.URL, err)
	}
	return session
}

func (a *App) connect(grant testseam.Grant, limit time.Duration) (*mcp.ClientSession, error) {
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-session", Version: "1"}, nil)
	session, err := client.Connect(context.Background(), &mcp.StreamableClientTransport{
		Endpoint: grant.URL, HTTPClient: &http.Client{Transport: bearer(grant.Token), Timeout: limit},
	}, nil)
	if err != nil {
		return nil, err
	}
	a.t.Cleanup(func() { _ = session.Close() })
	return session, nil
}

// CallTool calls one MCP tool and decodes its structured reply into out.
func CallTool(ctx context.Context, s *mcp.ClientSession, name string, args, out any) error {
	res, err := s.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
	if err != nil {
		return err
	}
	return DecodeResult(res, out)
}

// DecodeResult reads a tool's structured reply into out; a reply marked as an error is an error
// with its text.
func DecodeResult(res *mcp.CallToolResult, out any) error {
	if res.IsError {
		return errors.New(ToolText(res))
	}
	raw, err := json.Marshal(res.StructuredContent)
	if err != nil {
		return err
	}
	return json.Unmarshal(raw, out)
}

// ToolText is the text content of a tool's reply.
func ToolText(res *mcp.CallToolResult) string {
	var b strings.Builder
	for _, c := range res.Content {
		if tc, ok := c.(*mcp.TextContent); ok {
			b.WriteString(tc.Text)
		}
	}
	return b.String()
}
