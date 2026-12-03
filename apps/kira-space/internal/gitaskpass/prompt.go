// Package gitaskpass is the credential broker plus GIT_ASKPASS/SSH_ASKPASS shim over a private unix
// socket; stdlib only, gitsession supplies the one Prompter.
package gitaskpass

import (
	"context"
	"regexp"
)

// Request is one prompt from git's askpass protocol; never logged or persisted, as Prompt can carry
// a typed username.
type Request struct {
	RepoID string
	// RepoLabel is the repository's folder name, for a prompt shown away from the repo.
	RepoLabel string
	Prompt    string
	Masked    bool
	// Confirm marks a yes/no prompt (OpenSSH SSH_ASKPASS_PROMPT=confirm): render Yes/No, Masked
	// false; any non-empty answer means confirmed.
	Confirm bool
}

// Prompter is supplied by gitsession; Ask returns ("", false) for every unanswered outcome and
// never blocks past ctx.
type Prompter interface {
	Ask(ctx context.Context, req Request) (string, bool)
}

// usernamePromptRe matches git's "Username for '<url>': ", the one askpass prompt that is no
// secret.
var usernamePromptRe = regexp.MustCompile(`(?i)^Username`)

// DeriveMasked reports whether the relayed UI masks prompt: anything unrecognised is masked, as the
// set of prompt shapes is open.
func DeriveMasked(prompt string) bool {
	return !usernamePromptRe.MatchString(prompt)
}
