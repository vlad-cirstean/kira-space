package dbmcp

import (
	"fmt"
	"log/slog"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// redirectRefusal is why a `>` or `>>` target is refused, "" when writable; parse already refuses
// `.git`.
func (s *Server) redirectRefusal(o ApprovalOrigin, c execcmd.Cmd) string {
	if len(c.Redirects) == 0 || o.Cwd == "" {
		return ""
	}
	target := c.Redirects[0]
	root, err := fileservice.Host().Resolve(o.Cwd)
	if err != nil {
		return ""
	}
	e := s.cfg.Exec
	if e == nil || e.Git == nil {
		return ""
	}
	// No answer is not "unprotected": the redirect is refused.
	unchecked := func(err error) string {
		slog.Warn("exec: check a redirect target", "scope", "dbmcp", "err", err)
		return fmt.Sprintf("exec refused: redirect %s %q could not be checked against protected files: %s. Run the command without the redirect. %s", target.Op, target.As, err, execNothingRan)
	}
	protected, err := e.Git.WriteProtected(root, target.Path)
	if err != nil {
		return unchecked(err)
	}
	if protected {
		return fmt.Sprintf("exec refused: redirect %s %q lands in the git dir of this checkout, which only git writes. Redirect to a file outside it. %s", target.Op, target.As, execNothingRan)
	}
	files, err := e.Git.ProtectedFiles(o)
	if err != nil {
		return unchecked(err)
	}
	for _, f := range files {
		real := f
		if dir, err := fileservice.Host().Resolve(filepath.Dir(f)); err == nil {
			real = filepath.Join(dir, filepath.Base(f))
		}
		if real == target.Path {
			return fmt.Sprintf("exec refused: redirect %s %q lands in a file Kira owns (%s). Redirect to another file. %s", target.Op, target.As, filepath.Base(f), execNothingRan)
		}
	}
	return ""
}
