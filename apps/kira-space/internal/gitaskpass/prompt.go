// Package gitaskpass is the credential broker plus GIT_ASKPASS/SSH_ASKPASS shim over a private unix socket. It imports stdlib only: gitsession supplies
// the one production Prompter (its Conn's credential waiters), so there is no dependency on gitsession or bridge.
package gitaskpass

import (
	"context"
	"regexp"
)

// Request is one prompt from git's askpass protocol. Never logged or persisted on either side of this boundary: Prompt can carry a username the user just typed.
type Request struct {
	RepoID string
	// RepoLabel is the repository's folder name, for a prompt shown away from the repo.
	RepoLabel string
	Prompt    string
	Masked    bool
	// Confirm marks a yes/no prompt (OpenSSH SSH_ASKPASS_PROMPT=confirm): render Yes/No, not a text field;
	// Masked is false. Only whether Ask answered (ok) matters, so any non-empty string means confirmed.
	Confirm bool
}

// Prompter is supplied by gitsession. Ask returns ("", false) for every unanswered outcome (dismissed, disconnected,
// timed out, cancelled) and never blocks past ctx.
type Prompter interface {
	Ask(ctx context.Context, req Request) (string, bool)
}

// usernamePromptRe matches git's "Username for '<url>': " shape, the one askpass prompt that is not a secret.
var usernamePromptRe = regexp.MustCompile(`(?i)^Username`)

// DeriveMasked reports whether prompt should be masked in the relayed UI: everything unrecognised is masked, since showing an unrecognised secret in the clear
// is the worse failure and the set of prompt shapes is not closed.
func DeriveMasked(prompt string) bool {
	return !usernamePromptRe.MatchString(prompt)
}
