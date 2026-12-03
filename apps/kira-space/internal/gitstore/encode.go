package gitstore

import (
	"encoding/binary"
	"strconv"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitwire"
)

// EncodeChunkFrame wraps chunk as a PackedCommitChunk gitwire.Frame ("KIG1"); uint32 columns are
// little-endian for TypeScript typed arrays.
func EncodeChunkFrame(chunk PackedChunk) []byte {
	b := flatbuffers.NewBuilder(estimateChunkSize(chunk))

	// Nested tables leaf-first: row DecorationRefs, RowDecorations, then chunk decorations.
	rowOffsets := make([]flatbuffers.UOffsetT, len(chunk.Decorations))
	for i, rd := range chunk.Decorations {
		refOffsets := make([]flatbuffers.UOffsetT, len(rd.Refs))
		for j, ref := range rd.Refs {
			refOffsets[j] = encodeDecorationRef(b, ref)
		}
		gitwire.RowDecorationsStartRefsVector(b, len(refOffsets))
		for i2 := len(refOffsets) - 1; i2 >= 0; i2-- {
			b.PrependUOffsetT(refOffsets[i2])
		}
		refsVec := b.EndVector(len(refOffsets))

		gitwire.RowDecorationsStart(b)
		gitwire.RowDecorationsAddRow(b, uint32(rd.Row))
		gitwire.RowDecorationsAddRefs(b, refsVec)
		rowOffsets[i] = gitwire.RowDecorationsEnd(b)
	}
	gitwire.PackedCommitChunkStartDecorationsVector(b, len(rowOffsets))
	for i := len(rowOffsets) - 1; i >= 0; i-- {
		b.PrependUOffsetT(rowOffsets[i])
	}
	decorationsVec := b.EndVector(len(rowOffsets))

	dictOffsets := make([]flatbuffers.UOffsetT, len(chunk.Dictionary))
	for i, s := range chunk.Dictionary {
		dictOffsets[i] = b.CreateString(s)
	}
	gitwire.PackedCommitChunkStartDictionaryVector(b, len(dictOffsets))
	for i := len(dictOffsets) - 1; i >= 0; i-- {
		b.PrependUOffsetT(dictOffsets[i])
	}
	dictVec := b.EndVector(len(dictOffsets))

	// Every column vector is created even at zero length: TypeScript decodes an omitted
	// `(required)` field as an error.
	shasVec := b.CreateByteVector(chunk.Shas)
	parentOffsetsVec := createUint32VectorLE(b, chunk.ParentOffsets)
	parentShasVec := b.CreateByteVector(chunk.ParentShas)
	identityIDsVec := createUint32VectorLE(b, chunk.IdentityIDs)
	timesVec := createUint32VectorLE(b, chunk.Times)
	subjectBytesVec := b.CreateByteVector(chunk.SubjectBytes)
	subjectOffsetsVec := createUint32VectorLE(b, chunk.SubjectOffsets)

	gitwire.PackedCommitChunkStart(b)
	gitwire.PackedCommitChunkAddFrom(b, uint32(chunk.From))
	gitwire.PackedCommitChunkAddTo(b, uint32(chunk.To))
	gitwire.PackedCommitChunkAddShaWidthBytes(b, chunk.ShaWidthBytes)
	gitwire.PackedCommitChunkAddShas(b, shasVec)
	gitwire.PackedCommitChunkAddParentOffsets(b, parentOffsetsVec)
	gitwire.PackedCommitChunkAddParentShas(b, parentShasVec)
	gitwire.PackedCommitChunkAddIdentityIds(b, identityIDsVec)
	gitwire.PackedCommitChunkAddTimes(b, timesVec)
	gitwire.PackedCommitChunkAddSubjectBytes(b, subjectBytesVec)
	gitwire.PackedCommitChunkAddSubjectOffsets(b, subjectOffsetsVec)
	gitwire.PackedCommitChunkAddDictionaryBase(b, chunk.DictionaryBase)
	gitwire.PackedCommitChunkAddDictionary(b, dictVec)
	gitwire.PackedCommitChunkAddDecorations(b, decorationsVec)
	chunkOffset := gitwire.PackedCommitChunkEnd(b)

	gitwire.FrameStart(b)
	gitwire.FrameAddPayloadType(b, gitwire.PayloadPackedCommitChunk)
	gitwire.FrameAddPayload(b, chunkOffset)
	frameOffset := gitwire.FrameEnd(b)

	gitwire.FinishFrameBuffer(b, frameOffset)
	return b.FinishedBytes()
}

// estimateChunkSize sizes the builder near its final size from the raw byte columns.
func estimateChunkSize(chunk PackedChunk) int {
	raw := len(chunk.Shas) + len(chunk.ParentShas) + len(chunk.SubjectBytes) +
		len(chunk.ParentOffsets)*4 + len(chunk.IdentityIDs)*4 + len(chunk.Times)*4 + len(chunk.SubjectOffsets)*4
	return raw + raw/8 + 512
}

func encodeDecorationRef(b *flatbuffers.Builder, ref porcelain.DecorationRef) flatbuffers.UOffsetT {
	kindOffset := b.CreateString(string(ref.Kind))
	var nameOffset flatbuffers.UOffsetT
	isHead := false
	switch ref.Kind {
	case porcelain.DecorationBranch:
		nameOffset = b.CreateString(ref.Name)
		isHead = ref.IsHead
	case porcelain.DecorationRemoteBranch, porcelain.DecorationTag:
		nameOffset = b.CreateString(ref.Name)
	case porcelain.DecorationHead:
	case porcelain.DecorationStash:
		// The schema has no numeric slot for a stash decoration; the index travels as decimal in
		// the "name" slot.
		nameOffset = b.CreateString(strconv.Itoa(ref.Index))
	}

	gitwire.DecorationRefStart(b)
	gitwire.DecorationRefAddKind(b, kindOffset)
	if nameOffset != 0 {
		gitwire.DecorationRefAddName(b, nameOffset)
	}
	gitwire.DecorationRefAddIsHead(b, isHead)
	return gitwire.DecorationRefEnd(b)
}

// createUint32VectorLE writes v as a little-endian uint32 `[ubyte]` column.
func createUint32VectorLE(b *flatbuffers.Builder, v []uint32) flatbuffers.UOffsetT {
	raw := make([]byte, len(v)*4)
	for i, x := range v {
		binary.LittleEndian.PutUint32(raw[i*4:], x)
	}
	return b.CreateByteVector(raw)
}
