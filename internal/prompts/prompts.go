// Owners keep their queues and answers; the router holds metadata only.
package prompts

type Kind string

const (
	KindSchedule      Kind = "schedule"
	KindGitCredential Kind = "git-credential"
	KindHandover      Kind = "handover"
	KindMobilePairing Kind = "mobile-pairing"
	KindUpdate        Kind = "update"
	KindQuit          Kind = "quit"
	// KindStopWork confirms Stop all; Ref is a host id, or "all".
	KindStopWork Kind = "stop-work"
	// KindMasking is a connection with columns that need a masking review
	// (apps/kira-space/internal/maskreview); Ref is the connection id.
	KindMasking Kind = "masking"
	// KindMcpHeld is a connection the upgrade closed to agents, wholly or for query modes
	// (apps/kira-space/internal/connections); Ref is the connection id.
	KindMcpHeld Kind = "mcp-held"
	// KindApproval is one pending agent approval (internal/approvals); Ref is the item id.
	KindApproval Kind = "approval"
	// KindPrepared is agent-prepared SQL, curl or script
	// (apps/kira-space/internal/prepared); Ref is the item id.
	KindPrepared Kind = "prepared"
)

// Prompt is one popup, never carrying a statement, git prompt text, pairing code or params.
type Prompt struct {
	// ID is "<kind>:<ref>".
	ID   string `json:"id"`
	Kind Kind   `json:"kind"`
	Ref  string `json:"ref"`
	// Origin is the window key the popup came from; "" is generic (cron, MCP, phone, background
	// git).
	Origin    string `json:"origin"`
	Title     string `json:"title"`
	CreatedAt int64  `json:"createdAt"`
}

// Routed is a Prompt with the window that shows it; Target "" means queued until a window opens.
type Routed struct {
	Prompt
	Target string `json:"target"`
}

// Sink is how an owner registers and withdraws its popups; a nil Sink drops both.
type Sink interface {
	Open(Prompt)
	Close(id string)
}

func ID(k Kind, ref string) string { return string(k) + ":" + ref }
