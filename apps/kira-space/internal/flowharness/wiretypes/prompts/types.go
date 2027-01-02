package prompts

type ClaimArgs struct {
	ID        string `json:"id"`
	WindowKey string `json:"windowKey"`
}

type RaiseArgs struct {
	Kind Kind   `json:"kind"`
	Ref  string `json:"ref"`
}

type Kind string

type Prompt struct {
	ID        string `json:"id"`
	Kind      Kind   `json:"kind"`
	Ref       string `json:"ref"`
	Origin    string `json:"origin"`
	Title     string `json:"title"`
	CreatedAt int64  `json:"createdAt"`
}

type Routed struct {
	Prompt
	Target string `json:"target"`
}

const KindSchedule Kind = "schedule"
const KindGitCredential Kind = "git-credential"
const KindHandover Kind = "handover"
const KindMobilePairing Kind = "mobile-pairing"
const KindUpdate Kind = "update"
const KindQuit Kind = "quit"
const KindStopWork Kind = "stop-work"
const KindMasking Kind = "masking"
const KindMcpHeld Kind = "mcp-held"
const KindApproval Kind = "approval"
const KindPrepared Kind = "prepared"
