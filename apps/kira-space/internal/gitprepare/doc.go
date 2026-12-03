// Package gitprepare spawns user-authored shell scripts: the worktree prepare script, ADE
// setup/stage/deploy scripts and the ADE agent command (via agentmcp). Callers pick script, directory and
// environment; this package owns the mechanism.
//
// The command is the user's text from app settings or workflows, never repo files, and is never
// interpolated with app data: worktree path, branch and repo root reach the script only as environment
// values.
//
// Guards here:
//   - Environment scrub (script.go): no git or askpass redirect variable is inherited.
//   - stdin is the null device, never a pty.
//   - Setsid, so a group signal reaches descendants; SIGKILL to the group after timeout.
//   - Spec.Timeout is required; callers choose it.
//   - Output is sanitized (invalid UTF-8, control bytes, ANSI) and capped at 256 KiB and 500 lines.
//   - OnBatch is never called after Run returns.
//
// Guards in callers: gitsession/worktree.go validates the directory against `worktree list`, checks a
// sha256 staleness guard, allows one run per repository and holds no repository gate; ade claims one setup
// per branch independent of gitsession's slot and skips sha256 (it runs the stored script).
//
// There is no container, seatbelt or capability dropping: the script runs as the server's user with its
// filesystem and network access.
package gitprepare
