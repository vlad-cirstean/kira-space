package gitaskpass

// socketRequest/socketResponse are the whole protocol: one NUL-free JSON line each way over the broker's private socket. Never logged: a token, an opaque op id,
// git's prompt text and the user's answer are never written to a file, log line or database.
type socketRequest struct {
	Token  string `json:"token"`
	OpID   string `json:"opId"`
	Prompt string `json:"prompt"`
	// Confirm is true for a yes/no confirmation (OpenSSH SSH_ASKPASS_PROMPT=confirm): the relayed UI shows Yes/No, the helper never prints Answer, only OK matters.
	Confirm bool `json:"confirm,omitempty"`
}

type socketResponse struct {
	OK bool `json:"ok"`
	// Answer is present only when OK is true; the helper never inspects it otherwise.
	Answer string `json:"answer,omitempty"`
}
