// Package gitstore is a column-wise commit store: walk-ordered porcelain.CommitRecord rows plus a
// slice packer for the wire's PackedCommitChunk.
package gitstore

import (
	"math"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// Store is one walk's column-wise commit data, in append order.
type Store struct {
	shaWidth int // sha1 20 or sha256 32

	shas []byte // rowCount * shaWidth

	parentOffsets []uint32
	parentShas    []byte

	authorNameIDs, authorEmailIDs, committerNameIDs, committerEmailIDs []uint32
	authorTimes, committerTimes                                        []uint32

	subjectBytes   []byte
	subjectOffsets []uint32 // rowCount+1 cumulative byte offsets

	decorations map[int][]porcelain.DecorationRef // absolute row -> refs, rows that have any

	interner *Interner

	rowCount int
}

// New returns an empty Store.
func New() *Store {
	return &Store{
		parentOffsets:  []uint32{0},
		subjectOffsets: []uint32{0},
		decorations:    make(map[int][]porcelain.DecorationRef),
		interner:       NewInterner(),
	}
}

// clampTimestamp folds a signed unix-seconds value into the wire's uint32 column; out-of-range
// dates are not worth a wider column.
func clampTimestamp(t int64) uint32 {
	if t < 0 {
		return 0
	}
	if t > math.MaxUint32 {
		return math.MaxUint32
	}
	return uint32(t)
}

// Append adds one commit record as the next row, in walk order.
func (s *Store) Append(rec porcelain.CommitRecord) {
	if s.shaWidth == 0 {
		s.shaWidth = len(rec.SHA) / 2
	}

	s.shas = append(s.shas, hexToBytes(rec.SHA)...)

	for _, p := range rec.Parents {
		s.parentShas = append(s.parentShas, hexToBytes(p)...)
	}
	s.parentOffsets = append(s.parentOffsets, s.parentOffsets[len(s.parentOffsets)-1]+uint32(len(rec.Parents)))

	s.authorNameIDs = append(s.authorNameIDs, s.interner.Intern(rec.Author.Name))
	s.authorEmailIDs = append(s.authorEmailIDs, s.interner.Intern(rec.Author.Email))
	s.committerNameIDs = append(s.committerNameIDs, s.interner.Intern(rec.Committer.Name))
	s.committerEmailIDs = append(s.committerEmailIDs, s.interner.Intern(rec.Committer.Email))
	s.authorTimes = append(s.authorTimes, clampTimestamp(rec.Author.Timestamp))
	s.committerTimes = append(s.committerTimes, clampTimestamp(rec.Committer.Timestamp))

	s.subjectBytes = append(s.subjectBytes, rec.Subject...)
	s.subjectOffsets = append(s.subjectOffsets, uint32(len(s.subjectBytes)))

	if len(rec.Decoration) > 0 {
		s.decorations[s.rowCount] = rec.Decoration
	}

	s.rowCount++
}

// RowCount is the appended record count.
func (s *Store) RowCount() int { return s.rowCount }

// Clear empties the store when its walk is invalidated; it restarts from row 0.
func (s *Store) Clear() {
	*s = *New()
}
