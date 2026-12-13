package ade

// nickOf is the repo's nickname, else name, else its id: repoNickOf's rule.
func (tc *taskCtx) nickOf(codeRepoID string) string {
	return cmpNonEmpty(tc.nick[codeRepoID], codeRepoID)
}
