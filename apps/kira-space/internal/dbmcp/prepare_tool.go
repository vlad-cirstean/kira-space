package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/prepared"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
	"github.com/modelcontextprotocol/go-sdk/mcp"
	"mvdan.cc/sh/v3/syntax"
)

const prepareMaxBytes = 256 << 10

// PreparedSink takes what prepare hands over; the Kira window opens it, nothing here runs it.
type PreparedSink interface {
	Put(it prepared.Item, title string) (string, error)
}

type prepareArgs struct {
	Kind         string `json:"kind"`
	Text         string `json:"text"`
	ConnectionID string `json:"connectionId,omitempty"`
	Path         string `json:"path,omitempty"`
}

func (s *Server) addPrepareTool(srv *mcp.Server, src llmprompts.Source) {
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[prepareArgs](src, llmprompts.DbmcpToolPrepare.ID(),
		map[string]any{"text": llmprompts.LimitVars{Max: prepareMaxBytes >> 10}}), "kind", "text")
	sch.Properties["kind"].Enum = []any{string(prepared.KindSQL), string(prepared.KindCurl), string(prepared.KindScript)}
	mcp.AddTool(srv, &mcp.Tool{
		Name: "prepare", Description: llmprompts.DbmcpToolPrepare.Text(src, llmprompts.NoVars{}), InputSchema: sch,
	}, withPanicRecovery(s, "prepare", s.prepare))
}

// textProblem says why text cannot be prepared, "" when it can. A C0 control other than tab,
// newline and carriage return is refused: ESC in a pasted script could end bracketed paste early
// and run the rest.
func textProblem(text string) string {
	if !utf8.ValidString(text) {
		return "text must be UTF-8"
	}
	for _, r := range text {
		if r < 0x20 && r != '\t' && r != '\n' && r != '\r' || r == 0x7f {
			return "text must not contain control characters other than tab, newline and carriage return"
		}
	}
	return ""
}

// prepare queues the text for the user's window and answers prepared, never a result: nothing runs.
func (s *Server) prepare(_ context.Context, _ *mcp.CallToolRequest, args prepareArgs) (*mcp.CallToolResult, any, error) {
	kind := prepared.Kind(args.Kind)
	if kind != prepared.KindSQL && kind != prepared.KindCurl && kind != prepared.KindScript {
		return errResult("kind must be sql, curl or script")
	}
	if len(args.Text) > prepareMaxBytes {
		return errResult("text is over 256 KiB; prepare a shorter one")
	}
	if msg := textProblem(args.Text); msg != "" {
		return errResult(msg)
	}
	if strings.TrimSpace(args.Text) == "" {
		return errResult("text is required")
	}
	item := prepared.Item{Kind: kind, Text: args.Text}
	var title string
	switch kind {
	case prepared.KindSQL:
		if args.ConnectionID == "" {
			return errResult("connectionId is required for sql; get one from list")
		}
		summary, err := s.resolveEnabled(args.ConnectionID)
		if err != nil {
			return errResult(err.Error())
		}
		if !HasWriteConsole(summary.Kind) {
			return errResult(fmt.Sprintf("connection %q (%s) has no SQL console", summary.Name, summary.Kind))
		}
		item.ConnectionID, item.Path = summary.ID, args.Path
		title = i18n.T("backend.prompt.prepared.sql.title", map[string]string{"connection": summary.Name})
	case prepared.KindCurl:
		if args.ConnectionID != "" || args.Path != "" {
			return errResult("connectionId and path are for sql only")
		}
		if msg := curlShape(args.Text); msg != "" {
			return errResult(msg)
		}
		title = i18n.T("backend.prompt.prepared.curl.title", nil)
	default:
		if args.ConnectionID != "" || args.Path != "" {
			return errResult("connectionId and path are for sql only")
		}
		title = i18n.T("backend.prompt.prepared.script.title", nil)
	}
	if _, err := s.cfg.Prepared.Put(item, title); err != nil {
		var full prepared.ErrFull
		if errors.As(err, &full) {
			return errResult(err.Error())
		}
		return nil, nil, fmt.Errorf("dbmcp: prepare: %w", err)
	}
	return textResult("prepared")
}

// curlShape returns a refusal for text that is not exactly one plain curl command, "" for ok. The
// TS parser stays the one that reads it; this only keeps pipes, lists and redirects out.
func curlShape(text string) string {
	f, err := syntax.NewParser().Parse(strings.NewReader(text), "")
	if err != nil {
		return "curl does not parse: " + err.Error()
	}
	const notOne = "text must be one curl command, no pipes, &&, ; or redirects"
	if len(f.Stmts) != 1 {
		return notOne
	}
	st := f.Stmts[0]
	call, ok := st.Cmd.(*syntax.CallExpr)
	if !ok || st.Negated || st.Background || st.Coprocess || len(st.Redirs) > 0 || len(call.Assigns) > 0 || len(call.Args) == 0 {
		return notOne
	}
	if call.Args[0].Lit() != "curl" {
		return notOne
	}
	return ""
}
