package dbmcp

import (
	"fmt"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// redirectRefusal is why a `>` or `>>` target is refused, "" when it may be written. Exec writes the file
// outside the sandbox, so it refuses what the sandbox denies the agent: the checkout's git dir and a linked
// worktree's link files (agentsandbox.GitLayout.WriteProtected) and the Kira-owned files of the task folder.
// A `.git` path component is already refused at parse time; this covers the layout the session folder has.
func (s *Server) redirectRefusal(o ApprovalOrigin, c execcmd.Cmd) string {
	if len(c.Redirects) == 0 || o.Cwd == "" {
		return ""
	}
	target := c.Redirects[0]
	root, err := fileservice.Host().Resolve(o.Cwd)
	if err != nil {
		return ""
	}
	if g, ok, perr := agentsandbox.ProbeGit(root); perr == nil && ok && g.WriteProtected(target.Path) {
		return fmt.Sprintf("exec refused: redirect %s %q lands in the git dir of this checkout, which only git writes. Redirect to a file outside it. %s", target.Op, target.As, execNothingRan)
	}
	if e := s.cfg.Exec; e != nil && e.Git != nil {
		for _, f := range e.Git.ProtectedFiles(o) {
			real := f
			if dir, err := fileservice.Host().Resolve(filepath.Dir(f)); err == nil {
				real = filepath.Join(dir, filepath.Base(f))
			}
			if real == target.Path {
				return fmt.Sprintf("exec refused: redirect %s %q lands in a file Kira owns (%s). Redirect to another file. %s", target.Op, target.As, filepath.Base(f), execNothingRan)
			}
		}
	}
	return ""
}
