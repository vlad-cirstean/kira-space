package wirestream

import (
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"testing"

	flatbuffers "github.com/google/flatbuffers/go"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/gitwire"
)

type Chunk struct {
	JSON json.RawMessage
	Blob []byte
}

type GraphMeta struct {
	RepoID    string `json:"repoId"`
	Seq       int    `json:"seq"`
	From      int    `json:"from"`
	To        int    `json:"to"`
	Source    string `json:"source"`
	Remaining int    `json:"remaining"`
	Exhausted bool   `json:"exhausted"`
}

// GraphRow is one decoded commit row.
type GraphRow struct {
	Sha     string
	Parents []string
	Time    uint32
	Subject string
	Refs    []GraphRef
}

type GraphRef struct {
	Kind, Name string
	IsHead     bool
}

func (c Chunk) Graph(t testing.TB) (GraphMeta, []GraphRow) {
	t.Helper()
	var meta GraphMeta
	if err := json.Unmarshal(c.JSON, &meta); err != nil {
		t.Fatalf("graph chunk meta: %v", err)
	}
	if !gitwire.FrameBufferHasIdentifier(c.Blob) {
		t.Fatal("graph chunk blob lacks the KIG1 identifier")
	}
	frame := gitwire.GetRootAsFrame(c.Blob, 0)
	if frame.PayloadType() != gitwire.PayloadPackedCommitChunk {
		t.Fatalf("graph chunk payload type %v", frame.PayloadType())
	}
	var tab flatbuffers.Table
	if !frame.Payload(&tab) {
		t.Fatal("graph chunk has no payload")
	}
	pc := new(gitwire.PackedCommitChunk)
	pc.Init(tab.Bytes, tab.Pos)

	width := int(pc.ShaWidthBytes())
	shas := pc.ShasBytes()
	rows := make([]GraphRow, 0, len(shas)/max(width, 1))
	u32 := func(raw []byte) []uint32 {
		out := make([]uint32, len(raw)/4)
		for i := range out {
			out[i] = binary.LittleEndian.Uint32(raw[i*4:])
		}
		return out
	}
	parentOffsets, times := u32(pc.ParentOffsetsBytes()), u32(pc.TimesBytes())
	subjectOffsets, subjectBytes := u32(pc.SubjectOffsetsBytes()), pc.SubjectBytesBytes()
	parentShas := pc.ParentShasBytes()
	for i := 0; width > 0 && i < len(shas)/width; i++ {
		row := GraphRow{Sha: hex.EncodeToString(shas[i*width : (i+1)*width]), Time: times[i*2]}
		for p := parentOffsets[i]; p < parentOffsets[i+1]; p++ {
			row.Parents = append(row.Parents, hex.EncodeToString(parentShas[int(p)*width:int(p+1)*width]))
		}
		row.Subject = string(subjectBytes[subjectOffsets[i]:subjectOffsets[i+1]])
		rows = append(rows, row)
	}
	for i := 0; i < pc.DecorationsLength(); i++ {
		var rd gitwire.RowDecorations
		pc.Decorations(&rd, i)
		for j := 0; j < rd.RefsLength(); j++ {
			var ref gitwire.DecorationRef
			rd.Refs(&ref, j)
			rows[rd.Row()].Refs = append(rows[rd.Row()].Refs, GraphRef{Kind: string(ref.Kind()), Name: string(ref.Name()), IsHead: ref.IsHead()})
		}
	}
	return meta, rows
}
