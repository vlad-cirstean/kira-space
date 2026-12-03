package githost

import "context"

// LineComment is a new comment on lines of one file at a change request's head.
type LineComment struct {
	Path      string // repo-relative, forward slashes
	Start     int
	End       int
	EndColumn int
	CommitSHA string
	Body      string
}

// ChangeRequestLineComments is optional: a provider that comments on file lines of a change request
// (right side); failure is in Status.
type ChangeRequestLineComments interface {
	CommentOnLines(ctx context.Context, r Repo, number int, c LineComment) Status
}
