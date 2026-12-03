package gitrpc

import (
	"context"
	"encoding/json"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// validRefArg guards the one entrance of a client-supplied ref into an argv: non-empty, no leading "-".
// `merge-base` takes revisions as separate tokens, so a "-"-prefixed base would be a flag (`--independent`
// exits 0 with a sha, misread as "shares history").
func validRefArg(field, value string) error {
	if value == "" {
		return ipcerr.Contract("gitrpc: %s must not be empty", field)
	}
	if strings.HasPrefix(value, "-") {
		return ipcerr.Contract("gitrpc: %s must not begin with '-'", field)
	}
	return nil
}

func (r *Router) handleReviewResolveBase(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.resolveBase", params,
		func(p ReviewResolveBaseParams) (string, error) {
			if err := requireNonEmpty("review.resolveBase", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if p.Base != nil {
				if err := validRefArg("base", *p.Base); err != nil {
					return "", err
				}
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewResolveBaseParams) (gitreview.BaseResolution, error) {
			result, err := entry.ResolveReviewBase(ctx, p.Branch, p.Base)
			if err != nil {
				return gitreview.BaseResolution{}, mapGitError(err)
			}
			return result, nil
		},
	)
}
