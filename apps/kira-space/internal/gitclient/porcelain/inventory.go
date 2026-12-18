package porcelain

import (
	"fmt"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// InventoryFormat is BranchInventory's for-each-ref format, %00-delimited and framed by field
// count; authoremail uses :trim: so isMine matches `git config user.email`.
const InventoryFormat = "%(refname)%00%(objectname)%00%(committerdate:unix)%00%(authorname)%00" +
	"%(authoremail:trim)%00%(worktreepath)%00%(upstream)%00%(upstream:track)%00"

const inventoryFieldCount = 8

// InventoryArgs is BranchInventory's spawn: all local and remote-tracking branches, newest first,
// excluding refs/remotes/HEAD.
func InventoryArgs() []string {
	return []string{
		"for-each-ref", "--format=" + InventoryFormat, "--sort=-committerdate",
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
}

// InventoryRef is one parsed BranchInventory row.
type InventoryRef struct {
	Ref, Short, Tip string
	Remote          string
	CommitterUnix   int64
	AuthorName      string
	AuthorEmail     string
	WorktreePath    string
	Upstream        string
	UpstreamAhead   int
	UpstreamBehind  int
	UpstreamGone    bool
}

// splitInventoryRef splits heads from remotes like classifyRef but peels the remote name off,
// keying local and remote-only branches in one short-name space.
func splitInventoryRef(refname string) (short, remote string) {
	switch {
	case strings.HasPrefix(refname, "refs/heads/"):
		return refname[len("refs/heads/"):], ""
	case strings.HasPrefix(refname, "refs/remotes/"):
		rest := refname[len("refs/remotes/"):]
		if i := strings.IndexByte(rest, '/'); i >= 0 {
			return rest[i+1:], rest[:i]
		}
		return rest, ""
	default:
		return refname, ""
	}
}

func parseInventoryRow(fields [][]byte) (InventoryRef, error) {
	if len(fields) != inventoryFieldCount {
		return InventoryRef{}, fmt.Errorf("porcelain: inventory record has %d fields, want %d", len(fields), inventoryFieldCount)
	}
	refname := string(fields[0])
	tip := string(fields[1])
	committerUnix, _ := strconv.ParseInt(string(fields[2]), 10, 64)
	authorName := string(fields[3])
	authorEmail := string(fields[4])
	// NFC like refs.go, matching gitsession's Root.
	worktreePath := gitpath.NFC(string(fields[5]))
	upstream := string(fields[6])
	trackRaw := string(fields[7])

	short, remote := splitInventoryRef(refname)
	ref := InventoryRef{
		Ref: refname, Short: short, Tip: tip, Remote: remote,
		CommitterUnix: committerUnix, AuthorName: authorName, AuthorEmail: authorEmail,
		WorktreePath: worktreePath, Upstream: upstream,
	}
	switch t := parseTrack(trackRaw).(type) {
	case RefTrack:
		ref.UpstreamAhead, ref.UpstreamBehind = t.Ahead, t.Behind
	case string: // "gone"
		ref.UpstreamGone = true
	}
	return ref, nil
}

// ParseInventory parses InventoryArgs' NUL-framed stream; empty input is zero rows.
func ParseInventory(raw []byte) ([]InventoryRef, error) {
	records, err := splitNULRecords(raw, inventoryFieldCount)
	if err != nil {
		return nil, fmt.Errorf("porcelain: inventory stream: %w", err)
	}
	if records == nil {
		return nil, nil
	}
	rows := make([]InventoryRef, 0, len(records))
	for _, fields := range records {
		row, err := parseInventoryRow(fields)
		if err != nil {
			return nil, err
		}
		rows = append(rows, row)
	}
	return rows, nil
}

// SnapshotFormat is the passive reconcile's lean for-each-ref format: no committer date or
// upstream:track, which walk history per tracked branch.
const SnapshotFormat = "%(refname)%00%(objectname)%00%(worktreepath)%00%(upstream)%00"

const snapshotFieldCount = 4

// SnapshotArgs is the lean spawn: unsorted local and remote-tracking branches, excluding
// refs/remotes/HEAD.
func SnapshotArgs() []string {
	return []string{
		"for-each-ref", "--format=" + SnapshotFormat,
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
}

// ParseSnapshot parses SnapshotArgs' NUL-framed stream into InventoryRef rows carrying Ref, Short,
// Tip, Remote, WorktreePath and Upstream only; empty input is zero rows.
func ParseSnapshot(raw []byte) ([]InventoryRef, error) {
	records, err := splitNULRecords(raw, snapshotFieldCount)
	if err != nil {
		return nil, fmt.Errorf("porcelain: snapshot stream: %w", err)
	}
	rows := make([]InventoryRef, 0, len(records))
	for _, f := range records {
		short, remote := splitInventoryRef(string(f[0]))
		rows = append(rows, InventoryRef{
			Ref: string(f[0]), Short: short, Remote: remote, Tip: string(f[1]),
			WorktreePath: gitpath.NFC(string(f[2])), Upstream: string(f[3]),
		})
	}
	return rows, nil
}
