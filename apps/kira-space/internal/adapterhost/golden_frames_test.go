package adapterhost

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// goldenFrame is encodeResponse output that apps/kira-space-gpui/crates/kira-wire/tests/frames.rs
// decodes field by field, so an encode slip cannot hide behind a matching test encoder.
type goldenFrame struct {
	name    string
	payload any
}

func ip(v int) *int      { return &v }
func i64(v int64) *int64 { return &v }

func goldenFrames(t *testing.T) []goldenFrame {
	t.Helper()
	const fetchedAt = 1_700_000_000_000

	tab := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "id", DataType: "bigint", TypeClass: page.TypeClassNumber, IsPrimaryKey: true},
		{Name: "note", DataType: "text", TypeClass: page.TypeClassText, Nullable: true},
		{Name: "doc", DataType: "jsonb", TypeClass: page.TypeClassJSON, Nullable: true, Generated: true},
	})
	long := strings.Repeat("x", page.MaxCellBytes+10)
	for _, row := range [][]*string{
		{strp("1"), strp("hello"), strp(`{"a":1}`)},
		{strp("2"), nil, nil},
		{strp("3"), strp(""), strp(long)},
	} {
		if err := tab.AppendRow(row); err != nil {
			t.Fatal(err)
		}
	}
	keyset := tab.Finish(page.PagePosition{PageSize: 100, HasMore: true, NextToken: strp("next"), PrevToken: strp("prev"), Strategy: "keyset"})
	keyset.FetchedAt = fetchedAt

	offsetTab := page.NewTabularPageBuilder([]page.ColumnDescriptor{{Name: "n", DataType: "int", TypeClass: page.TypeClassNumber}})
	_ = offsetTab.AppendRow([]*string{strp("7")})
	offsetPage := offsetTab.Finish(page.UnpagedPosition(1))
	offsetPage.FetchedAt = fetchedAt

	doc := page.NewDocumentPageBuilder(false)
	doc.Push(`"a"`, `{"k":1}`)
	doc.Push(`"b"`, `{}`)
	docPage := doc.Finish(page.PagePosition{Offset: ip(20), PageSize: 10, HasMore: true, Strategy: "cursor", NextToken: strp("cur")})
	docPage.FetchedAt = fetchedAt

	hash := page.NewKeyValuePageBuilder("hash", i64(5000), i64(88), false)
	hash.Push("f1", "v1")
	hashPage := hash.Finish(page.UnpagedPosition(1))
	hashPage.FetchedAt = fetchedAt

	str := page.NewKeyValuePageBuilder("string", nil, nil, true)
	str.Push("value", "x")
	strPage := str.Finish(page.UnpagedPosition(1))
	strPage.FetchedAt = fetchedAt

	zeroTTL := page.NewKeyValuePageBuilder("object", i64(0), i64(0), true)
	zeroTTL.Push("etag", "abc")
	zeroTTLPage := zeroTTL.Finish(page.UnpagedPosition(1))
	zeroTTLPage.FetchedAt = fetchedAt

	stream := page.NewStreamPageBuilder(ip(30))
	stream.Push(page.StreamRow{Key: strp("k0"), Headers: "{}", Attrs: `{"partition":0}`, Timestamp: strp("2024-01-01T00:00:00.000Z"), Body: strp("body")})
	stream.Push(page.StreamRow{Headers: "{}", Attrs: "{}"})
	streamPage := stream.Finish(page.PagePosition{PageSize: 2, Strategy: "batch"})
	streamPage.FetchedAt = fetchedAt

	noVisibility := page.NewStreamPageBuilder(nil)
	noVisibility.Push(page.StreamRow{Headers: "{}", Attrs: "{}", Body: strp("")})
	noVisibilityPage := noVisibility.Finish(page.PagePosition{Offset: ip(0), PageSize: 1, Strategy: "offsetWindow"})
	noVisibilityPage.FetchedAt = fetchedAt

	return []goldenFrame{
		{"tabular-keyset", ReadResponse{Page: keyset, Source: "server"}},
		{"tabular-offset-cache", ReadResponse{Page: offsetPage, Source: "cache"}},
		{"document-cursor", ReadResponse{Page: docPage, Source: "server"}},
		{"keyvalue-hash-ttl", ReadResponse{Page: hashPage, Source: "server"}},
		{"keyvalue-string-nottl", ReadResponse{Page: strPage, Source: "server"}},
		{"keyvalue-object-zero", ReadResponse{Page: zeroTTLPage, Source: "server"}},
		{"stream-visibility-null-row", ReadResponse{Page: streamPage, Source: "server"}},
		{"stream-novisibility", ReadResponse{Page: noVisibilityPage, Source: "server"}},
	}
}

type dump = map[string]any

// wide turns bytes into numbers, which a reader without a base64 decoder can compare.
func wide(b []byte) []int {
	out := make([]int, len(b))
	for i, v := range b {
		out[i] = int(v)
	}
	return out
}

func list(v []uint32) []uint32 { return append([]uint32{}, v...) }

func dumpChunk(c page.Chunk) dump {
	return dump{
		"data": wide(c.Data), "offsets": list(c.Offsets), "nulls": wide(c.Nulls),
		"truncated": list(c.Truncated), "binary": list(c.Binary),
	}
}

// dumpPage lists every field of the page the frame must carry, read from the page itself and not
// from the encoded bytes.
func dumpPage(t *testing.T, p page.Page) dump {
	t.Helper()
	position := func(p page.PagePosition) dump {
		return dump{
			"offset": p.Offset, "pageSize": p.PageSize, "hasMore": p.HasMore, "nextToken": p.NextToken,
			"prevToken": p.PrevToken, "strategy": p.Strategy, "truncated": p.Truncated,
		}
	}
	switch p := p.(type) {
	case page.TabularPage:
		chunks := make([]dump, len(p.Chunks))
		for i, c := range p.Chunks {
			chunks[i] = dumpChunk(c)
		}
		return dump{
			"type": "tabular", "columns": p.Columns, "rowCount": p.RowCount, "chunks": chunks,
			"position": position(p.Position), "truncatedCells": p.TruncatedCells, "byteSize": p.ByteSize,
			"fetchedAt": p.FetchedAt,
		}
	case page.DocumentPage:
		return dump{
			"type": "document", "position": position(p.Position), "ids": dumpChunk(p.IDs),
			"bodies": dumpChunk(p.Bodies), "rowCount": p.RowCount, "byteSize": p.ByteSize,
			"fetchedAt": p.FetchedAt,
		}
	case page.KeyValuePage:
		return dump{
			"type": "keyvalue", "position": position(p.Position), "redisType": p.RedisType,
			"ttlMs": p.TTLMs, "memoryBytes": p.MemoryBytes, "fields": dumpChunk(p.Fields),
			"values": dumpChunk(p.Values), "rowCount": p.RowCount, "byteSize": p.ByteSize,
			"fetchedAt": p.FetchedAt,
		}
	case page.StreamPage:
		return dump{
			"type": "stream", "position": position(p.Position), "keys": dumpChunk(p.Keys),
			"headers": dumpChunk(p.Headers), "attrs": dumpChunk(p.Attrs),
			"timestamps": dumpChunk(p.Timestamps), "bodies": dumpChunk(p.Bodies),
			"rowCount": p.RowCount, "byteSize": p.ByteSize, "fetchedAt": p.FetchedAt,
			"visibilityTimeoutSeconds": p.VisibilityTimeoutSeconds, "maxReceiveCount": p.MaxReceiveCount,
		}
	default:
		t.Fatalf("no dump for %T", p)
		return nil
	}
}

func parsed(t *testing.T, raw []byte) any {
	t.Helper()
	var v any
	if err := json.Unmarshal(raw, &v); err != nil {
		t.Fatal(err)
	}
	return v
}

// TestGoldenFrames_MatchCommittedBytes encodes each payload via encodeResponse (id 7) and compares
// with testdata/frames/<name>.bin, and the field dump the Rust reader checks with <name>.json;
// KIRA_IPC_FIXTURES=write rewrites both.
func TestGoldenFrames_MatchCommittedBytes(t *testing.T) {
	for _, g := range goldenFrames(t) {
		t.Run(g.name, func(t *testing.T) {
			got, err := encodeResponse(7, g.payload)
			if err != nil {
				t.Fatal(err)
			}
			response, ok := g.payload.(ReadResponse)
			if !ok {
				t.Fatalf("no dump for %T", g.payload)
			}
			fields, err := json.MarshalIndent(dump{"id": 7, "source": response.Source, "page": dumpPage(t, response.Page)}, "", "  ")
			if err != nil {
				t.Fatal(err)
			}
			path := filepath.Join("testdata", "frames", g.name+".bin")
			dumpPath := filepath.Join("testdata", "frames", g.name+".json")
			if os.Getenv("KIRA_IPC_FIXTURES") == "write" {
				if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(path, got, 0o644); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(dumpPath, append(fields, '\n'), 0o644); err != nil {
					t.Fatal(err)
				}
				return
			}
			want, err := os.ReadFile(path)
			if err != nil {
				t.Fatalf("read golden %s: %v (regenerate with KIRA_IPC_FIXTURES=write)", path, err)
			}
			if !bytes.Equal(got, want) {
				t.Fatalf("%s: encoded frame differs from golden (%d vs %d bytes); regenerate with KIRA_IPC_FIXTURES=write and update tests/unit/frame-golden.spec.ts", g.name, len(got), len(want))
			}
			committed, err := os.ReadFile(dumpPath)
			if err != nil {
				t.Fatalf("read dump %s: %v (regenerate with KIRA_IPC_FIXTURES=write)", dumpPath, err)
			}
			if !reflect.DeepEqual(parsed(t, committed), parsed(t, fields)) {
				t.Fatalf("%s: dump differs from the page; regenerate with KIRA_IPC_FIXTURES=write", g.name)
			}
		})
	}
}
