package porcelain

import (
	"fmt"
	"strconv"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// BranchListFormat is the lean for-each-ref format for pick-a-branch lists. It leaves out
// the upstream ahead/behind counts: git walks history once per tracking branch for them.
const BranchListFormat = "%(refname)%00%(committerdate:unix)%00%(authorname)%00%(authoremail:trim)%00" +
	"%(upstream:short)%00%(worktreepath)%00%(HEAD)%00%(contents:subject)%00"

const branchListFieldCount = 8

// BranchListArgs is the spawn: all local and remote-tracking branches, newest first, excluding
// refs/remotes/HEAD.
func BranchListArgs() []string {
	return []string{
		"for-each-ref", "--format=" + BranchListFormat, "--sort=-committerdate",
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
}

// BranchListRow is one parsed BranchListArgs row.
type BranchListRow struct {
	Ref, Short, Remote string
	CommitterUnix      int64
	AuthorName         string
	AuthorEmail        string
	Upstream           string
	WorktreePath       string
	Subject            string
	IsHead             bool
}

// ParseBranchList parses BranchListArgs' NUL-framed stream; empty input is zero rows.
func ParseBranchList(raw []byte) ([]BranchListRow, error) {
	records, err := splitNULRecords(raw, branchListFieldCount)
	if err != nil {
		return nil, fmt.Errorf("porcelain: branch list stream: %w", err)
	}
	rows := make([]BranchListRow, 0, len(records))
	for _, f := range records {
		refname := string(f[0])
		short, remote := splitInventoryRef(refname)
		unix, _ := strconv.ParseInt(string(f[1]), 10, 64)
		rows = append(rows, BranchListRow{
			Ref: refname, Short: short, Remote: remote, CommitterUnix: unix,
			AuthorName: string(f[2]), AuthorEmail: string(f[3]), Upstream: string(f[4]),
			WorktreePath: gitpath.NFC(string(f[5])), IsHead: string(f[6]) == "*", Subject: string(f[7]),
		})
	}
	return rows, nil
}
