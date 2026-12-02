package dbmcp

import (
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const (
	// apiScriptInputBytes bounds script.input, like the request body.
	apiScriptInputBytes = 1 << 20
	// transformBodyBytes is the masked body a transform reads; the agent cap applies to what it gets back.
	transformBodyBytes = agentapi.MaxScriptBodyBytes
	// transformInputBytes is the engine input budget of a transform: body text, raw json and headers.
	transformInputBytes = 8 << 20
	// apiScriptInputDisplay bounds the script input preview in the approval card.
	apiScriptInputDisplay = 2 << 10
	maxAPIResultBytes     = 512 << 10
)

const (
	apiScriptsOff   = "scripts are turned off in Kira Space's Studio MCP settings"
	apiScriptEmpty  = "script needs prepare, transform or both"
	apiScriptNoPrep = "script.input needs script.prepare"
)

// apiScripts is what the handler holds from decode to delivery; the approval card shows these strings.
// The text the user approves is the text that runs: nothing edits it in between.
type apiScripts struct {
	Prepare, Transform string
	Input              json.RawMessage
	Changed            []string // set by prepare: the request fields it returned
	kept               *keptRun // nil unless a script mentions plain or secret
}

// apiOutcome is everything the final point needs: the raw masked response, and the transform output or failure.
type apiOutcome struct {
	Raw         agentapi.Result
	Transformed json.RawMessage // nil without a transform or on failure
	Failure     string          // transform failure text, "" otherwise
	// Inputs says what became of each declared input; empty without inputs.
	Inputs []agentapi.InputStatus
}

func (sc *apiScripts) hasTransform() bool { return sc != nil && sc.Transform != "" }

func (s *Server) maskText(raw agentapi.Result, text string) string {
	if raw.Mask == nil {
		return text
	}
	return raw.Mask(text)
}

func (sc *apiScripts) dropKept() {
	if sc != nil {
		sc.kept.drop()
	}
}

// apiAgentResult is what the agent receives: the failure text, the transform's result with a summary of
// the values it kept, or the masked response as is.
func apiAgentResult(sc *apiScripts, o apiOutcome, saved []keptSummary, failed []keptFailure, deleted []string) (*mcp.CallToolResult, any, error) {
	if o.Failure != "" {
		return errResult(o.Failure)
	}
	if o.Raw.Truncated && !o.Raw.Binary {
		o.Raw.Hint = fmt.Sprintf("body cut: raise maxResponseBytes (max %d) or use a transform", apiMaxResponseBytes)
	}
	extras := []struct {
		key string
		v   any
		n   int
	}{{"inputs", o.Inputs, len(o.Inputs)}, {"tempSet", saved, len(saved)}, {"tempNotSet", failed, len(failed)}, {"tempDeleted", deleted, len(deleted)}}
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
	if sc.hasTransform() {
		return textResult(`{"output":` + string(o.Transformed) + tail + `}`)
	}
	if tail == "" {
		return jsonResult(o.Raw)
	}
	body, err := json.Marshal(o.Raw)
	if err != nil {
		return nil, nil, fmt.Errorf("dbmcp: encode result: %w", err)
	}
	return textResult(string(body[:len(body)-1]) + tail + `}`)
}

// apiTransformView is a run_query transform as the approval card shows it.
type apiTransformView struct {
	Source string `json:"source"`
	Hash   string `json:"hash"`
	// MayKeep are the temporary variables the transform may write or delete, with their sites in Source.
	MayKeep []keptMayKeep `json:"mayKeep"`
}
