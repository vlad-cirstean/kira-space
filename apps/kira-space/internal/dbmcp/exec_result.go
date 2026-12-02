package dbmcp

import (
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// maskText applies the response's request masker to text bound for the agent.
func (s *Server) maskText(raw agentapi.Result, text string) string {
	if raw.Mask == nil {
		return text
	}
	return raw.Mask(text)
}

// apiAgentResult is what the agent receives from an unfiltered curl: the masked response with the input and
// keep outcome appended.
func apiAgentResult(raw agentapi.Result, inputs []agentapi.InputStatus, saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error) {
	if raw.Truncated && !raw.Binary {
		raw.Hint = fmt.Sprintf("body cut: raise maxResponseBytes (max %d) or use select", apiMaxResponseBytes)
	}
	extras := []struct {
		key string
		v   any
		n   int
	}{{"inputs", inputs, len(inputs)}, {"tempSet", saved, len(saved)}, {"tempNotSet", failed, len(failed)}}
	tail := ""
	for _, f := range extras {
		if f.n == 0 {
			continue
		}
		b, err := json.Marshal(f.v)
		if err != nil {
			continue
		}
		tail += `,"` + f.key + `":` + string(b)
	}
	if tail == "" {
		return jsonResult(raw)
	}
	body, err := json.Marshal(raw)
	if err != nil {
		return nil, nil, fmt.Errorf("dbmcp: encode result: %w", err)
	}
	return textResult(string(body[:len(body)-1]) + tail + `}`)
}
