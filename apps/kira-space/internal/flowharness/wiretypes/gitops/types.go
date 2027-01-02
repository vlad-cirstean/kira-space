// Package gitops is the test copy of the wire types of apps/kira-space/internal/gitops.
package gitops

type RefUpdate struct {
	Ref    string  `json:"ref"`
	From   *string `json:"from"`
	To     *string `json:"to"`
	Forced bool    `json:"forced"`
}

const AutoStashMessagePrefix = "auto-stash: "
