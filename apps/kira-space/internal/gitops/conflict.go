package gitops

import (
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

func readTrimmed(path string) *string {
	b, _, err := fileservice.Host().Read(path, 0)
	if err != nil {
		return nil
	}
	trimmed := strings.TrimSpace(string(b))
	if trimmed == "" {
		return nil
	}
	return &trimmed
}

func pathExists(path string) bool {
	_, err := fileservice.Host().Stat(path)
	return err == nil
}

// ReadInProgressStateFiles reads gitDir's per-worktree state files — NEVER commonDir: every
// one of these lives per-worktree, and in a linked worktree that is <commonDir>/worktrees/<name>/,
// exactly what gitDir already is. A missing file is the zero value, never an error —
// os.ReadFile's error is swallowed by design, since "not there" is the answer 99% of the time and
// ClassifyInProgress has no use for the distinction. AUTO_MERGE is deliberately not read:
// upstream's probe found it left behind after an aborted cherry-pick, a stale artefact rather
// than a state signal.
//
// The reads run sequentially, not concurrently: stat/read calls on files almost certainly
// in the page cache, and a goroutine fan-out here would be a JavaScript Promise.all idiom for an
// I/O model Go does not have.
func ReadInProgressStateFiles(gitDir string) gitpreflight.InProgressStateFiles {
	// head-name/onto live under rebase-merge/ for a merge-backend rebase, but under
	// rebase-apply/ for an apply-backend one (or a plain `git am`, which shares the same
	// directory) — only one of the two directories is ever present at a time, so trying the
	// rebase-merge/ path first and falling back to rebase-apply/ is exactly equivalent to reading
	// whichever one exists.
	headName := readTrimmed(filepath.Join(gitDir, "rebase-merge", "head-name"))
	onto := readTrimmed(filepath.Join(gitDir, "rebase-merge", "onto"))
	if headName == nil {
		headName = readTrimmed(filepath.Join(gitDir, "rebase-apply", "head-name"))
	}
	if onto == nil {
		onto = readTrimmed(filepath.Join(gitDir, "rebase-apply", "onto"))
	}

	return gitpreflight.InProgressStateFiles{
		MergeHead:           readTrimmed(filepath.Join(gitDir, "MERGE_HEAD")),
		CherryPickHead:      readTrimmed(filepath.Join(gitDir, "CHERRY_PICK_HEAD")),
		RevertHead:          readTrimmed(filepath.Join(gitDir, "REVERT_HEAD")),
		BisectLog:           pathExists(filepath.Join(gitDir, "BISECT_LOG")),
		RebaseMergeDir:      pathExists(filepath.Join(gitDir, "rebase-merge")),
		RebaseApplyDir:      pathExists(filepath.Join(gitDir, "rebase-apply")),
		RebaseApplyApplying: pathExists(filepath.Join(gitDir, "rebase-apply", "applying")),
		RebaseHeadName:      headName,
		RebaseOnto:          onto,
		SequencerDir:        pathExists(filepath.Join(gitDir, "sequencer")),
		SequencerTodoKind:   readSequencerTodoKind(gitDir),
	}
}

// readSequencerTodoKind is the read: sequencer/todo's first non-comment, non-blank line names
// the pending command for a multi-commit revert or cherry-pick — "revert"/"pick" (git never
// abbreviates either token in this file, unlike interactive rebase's own todo). Mirrors git's own
// wt-status.c, which reads exactly this to label a sequencer state once every *_HEAD file is
// already gone. "" for a missing/empty file, or a first command this isn't (there is no other
// sequencer op — an interactive rebase's own todo lives in rebase-merge/, checked well before this
// is ever reached).
func readSequencerTodoKind(gitDir string) gitpreflight.InProgressKind {
	b, _, err := fileservice.Host().Read(filepath.Join(gitDir, "sequencer", "todo"), 0)
	if err != nil {
		return ""
	}
	for _, line := range strings.Split(string(b), "\n") {
		line = strings.TrimSpace(line)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		verb, _, _ := strings.Cut(line, " ")
		switch verb {
		case "revert":
			return gitpreflight.InProgressRevert
		case "pick":
			return gitpreflight.InProgressCherryPick
		default:
			return ""
		}
	}
	return ""
}

// abortVerb maps an InProgressKind to its git subcommand; AbortArgs appends `--abort`.
var abortVerb = map[gitpreflight.InProgressKind]string{
	gitpreflight.InProgressMerge:      "merge",
	gitpreflight.InProgressCherryPick: "cherry-pick",
	gitpreflight.InProgressRevert:     "revert",
	gitpreflight.InProgressRebase:     "rebase",
}

// AbortArgs is the argv that abandons an in-progress operation: every kind except unmergedOnly
// (there is no state file for git to abort). bisect has no --abort flag; its abort is
// `git bisect reset`.
func AbortArgs(kind gitpreflight.InProgressKind) ([]string, bool) {
	if kind == gitpreflight.InProgressBisect {
		return []string{"bisect", "reset"}, true
	}
	verb, ok := abortVerb[kind]
	if !ok {
		return nil, false
	}
	return []string{verb, "--abort"}, true
}
