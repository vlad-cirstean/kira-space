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

// ReadInProgressStateFiles reads gitDir's state files, never commonDir; AUTO_MERGE is skipped, as
// it lingers after an aborted cherry-pick.
func ReadInProgressStateFiles(gitDir string) gitpreflight.InProgressStateFiles {
	// head-name and onto live under rebase-merge/ (merge backend) or rebase-apply/ (apply backend,
	// `git am`); try rebase-merge/ first.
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

// readSequencerTodoKind reads sequencer/todo's first command: "revert" or "pick".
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

// abortVerb maps an InProgressKind to its git subcommand.
var abortVerb = map[gitpreflight.InProgressKind]string{
	gitpreflight.InProgressMerge:      "merge",
	gitpreflight.InProgressCherryPick: "cherry-pick",
	gitpreflight.InProgressRevert:     "revert",
	gitpreflight.InProgressRebase:     "rebase",
}

// AbortArgs is the argv that abandons an in-progress operation, except unmergedOnly; bisect aborts
// with `git bisect reset`.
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
