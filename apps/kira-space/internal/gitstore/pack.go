package gitstore

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"

// RowDecorations is one row's chunk-relative decoration refs.
type RowDecorations struct {
	Row  int // chunk-relative: absolute row minus PackedChunk.From
	Refs []porcelain.DecorationRef
}

// PackedChunk is PackSlice's output: Go-typed columns; little-endian conversion happens only in gitstore/encode.go.
type PackedChunk struct {
	From, To      int
	ShaWidthBytes uint8
	Shas          []byte
	// ParentOffsets has (To-From)+1 entries, CSR row pointers rebased to 0 at From.
	ParentOffsets []uint32
	ParentShas    []byte
	// IdentityIDs is 4 per row: authorName, authorEmail, committerName, committerEmail.
	IdentityIDs []uint32
	// Times is 2 per row: authorTime, committerTime.
	Times []uint32
	// SubjectBytes/SubjectOffsets: SubjectOffsets has (To-From)+1 entries, rebased to 0 at From.
	SubjectBytes   []byte
	SubjectOffsets []uint32
	// DictionaryBase is the first dictionary id this chunk defines; the receiver's interner must be at exactly this size.
	DictionaryBase uint32
	// Dictionary carries only strings interned since DictionaryBase, a delta.
	Dictionary  []string
	Decorations []RowDecorations
}

// PackSlice packs rows [from, to): CSR-rebased parents and subjects, interleaved identity/time columns,
// chunk-relative decorations, and the dictionary delta from dictionaryBase.
func (s *Store) PackSlice(from, to, dictionaryBase int) PackedChunk {
	rows := to - from

	shas := append([]byte(nil), s.shas[from*s.shaWidth:to*s.shaWidth]...)

	parentBase := s.parentOffsets[from]
	parentOffsets := make([]uint32, rows+1)
	for i := 0; i <= rows; i++ {
		parentOffsets[i] = s.parentOffsets[from+i] - parentBase
	}
	parentShas := append([]byte(nil), s.parentShas[int(parentBase)*s.shaWidth:int(s.parentOffsets[to])*s.shaWidth]...)

	identityIDs := make([]uint32, 0, rows*4)
	times := make([]uint32, 0, rows*2)
	for r := from; r < to; r++ {
		identityIDs = append(identityIDs, s.authorNameIDs[r], s.authorEmailIDs[r], s.committerNameIDs[r], s.committerEmailIDs[r])
		times = append(times, s.authorTimes[r], s.committerTimes[r])
	}

	subjectBase := s.subjectOffsets[from]
	subjectOffsets := make([]uint32, rows+1)
	for i := 0; i <= rows; i++ {
		subjectOffsets[i] = s.subjectOffsets[from+i] - subjectBase
	}
	subjectBytes := append([]byte(nil), s.subjectBytes[subjectBase:s.subjectOffsets[to]]...)

	var decorations []RowDecorations
	for r := from; r < to; r++ {
		if refs, ok := s.decorations[r]; ok && len(refs) > 0 {
			decorations = append(decorations, RowDecorations{Row: r - from, Refs: refs})
		}
	}

	return PackedChunk{
		From: from, To: to,
		ShaWidthBytes:  uint8(s.shaWidth),
		Shas:           shas,
		ParentOffsets:  parentOffsets,
		ParentShas:     parentShas,
		IdentityIDs:    identityIDs,
		Times:          times,
		SubjectBytes:   subjectBytes,
		SubjectOffsets: subjectOffsets,
		DictionaryBase: uint32(dictionaryBase),
		Dictionary:     s.interner.ValuesFrom(dictionaryBase),
		Decorations:    decorations,
	}
}
