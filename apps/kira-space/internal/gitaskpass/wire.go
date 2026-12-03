package gitaskpass

// socketRequest/socketResponse are the whole protocol: one NUL-free JSON line each way; tokens, op
// ids, prompts and answers are never logged.
type socketRequest struct {
	Token  string `json:"token"`
	OpID   string `json:"opId"`
	Prompt string `json:"prompt"`
	// Confirm is true for a yes/no confirmation (SSH_ASKPASS_PROMPT=confirm); the helper never
	// prints Answer.
	Confirm bool `json:"confirm,omitempty"`
}

type socketResponse struct {
	OK bool `json:"ok"`
	// Answer is present only when OK is true.
	Answer string `json:"answer,omitempty"`
}
