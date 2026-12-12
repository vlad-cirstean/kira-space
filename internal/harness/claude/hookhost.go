package claude

import (
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/hooks"
)

// StartHooks serves the listener the CLI's lifecycle hooks and statusline report into.
func (*Provider) StartHooks(o harness.HookOptions) (harness.HookListener, error) {
	srv, err := hooks.New(o)
	if err != nil {
		return nil, err
	}
	return srv, nil
}

// UsageWindows: the statusline and the stream both carry the 5-hour and weekly windows.
func (*Provider) UsageWindows() bool { return true }

// DecodeHook is how a runner-relayed hook body becomes an event; an event Kira does not track
// reports false.
func (*Provider) DecodeHook(terminalID string, body []byte) (harness.AgentEvent, bool, error) {
	return hooks.Codec{}.DecodeHook(terminalID, body)
}

// EncodeAnswer is the reply body that hands text back to the agent for ev.
func (*Provider) EncodeAnswer(ev harness.AgentEvent, text string) []byte {
	return hooks.Codec{}.EncodeAnswer(ev, text)
}
