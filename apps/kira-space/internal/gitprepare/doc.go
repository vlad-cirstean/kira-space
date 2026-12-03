// Package gitprepare spawns user-authored shell scripts: the worktree prepare script, ADE
// setup/stage/deploy scripts and the ADE agent command.
//
// The command is the user's text from settings or workflows, never repo files, and is never
// interpolated: worktree path, branch and repo root reach the script as environment values only.
//
// Guards here:
//   - Environment scrub (script.go): no git or askpass redirect variable is inherited.
//   - stdin is the null device, never a pty.
//   - Setsid, so a group signal reaches descendants; SIGKILL to the group after timeout.
//   - Output is sanitized and capped at 256 KiB and 500 lines.
//   - OnBatch is never called after Run returns.
//
// Callers add guards: gitsession/worktree.go validates the directory, checks a sha256
// staleness guard and allows one run per repository; ade claims one setup per branch.
//
// No sandbox: scripts run as the server's user.
package gitprepare
