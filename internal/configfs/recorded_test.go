package configfs

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"go.yaml.in/yaml/v3"
)

// The Rust port reads these answers back, so both sides stay byte for byte alike.
var update = flag.Bool("update", false, "rewrite the recorded answers of the Rust port")

const recordedDir = "../../apps/kira-space-gpui/crates/kira-config/testdata"

type rendered struct {
	Value  string `json:"value"`
	Header string `json:"header,omitempty"`
	Indent int    `json:"indent"`
	Flow   bool   `json:"flow,omitempty"`
	YAML   string `json:"yaml"`
}

type scalarAnswer struct {
	Text string `json:"text"`
	Tag  string `json:"tag"`
	JSON string `json:"json"`
}

type problemAnswer struct {
	Source  string `json:"source"`
	Line    int    `json:"line"`
	Path    string `json:"path"`
	Message string `json:"message"`
}

var recordedStrings = []string{
	"plain", "two words", "yes", "no", "on", "off", "y", "true", "TRUE", "null", "Null", "~", "", "1.0", "1.", ".5", "-.5e3",
	"1e3", "0x10", "0x", "0b11", "0o7", "007", "08", "09", "+1", "-1", "1_000", "1:30", "2001-01-01", "2001-1-1t1:2:3Z",
	"2001-13-01", "2001-01-01 10:00:00", "+.inf", "nan", "NaN", ".nan", "<<", "=", "<", " leading", "trailing ", "# hash",
	"a: b", "a:b", "x:", ": x", "a #b", "a,b", "[x]", "{flow}", "- dash", "-", "-x", "?", "?x", "|x", ">x", "@at", "*star",
	"&amp", "!bang", "%pct", "`tick", "'q", `quote"s'`, `back\slash`, "---x", "...", "ünï ✓", "é: 1", "emoji 😀",
	"tab\there", "a\u00a0b", "bell\a", "line1\nline2", "line1\nline2\n",
	"keep\n\n", "\n", "\nstartsnl", "  indented\nsecond", "\tindent\nx", "a \nb", "a\n \nb", "a\n b\n", "a\r\nb",
	"end space \n", "x\n\ny", "${secret:a}",
}

func recordedValues(t *testing.T) []string {
	t.Helper()
	marshal := func(v any) string {
		raw, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		return string(raw)
	}
	var out []string
	for _, s := range recordedStrings {
		out = append(out, marshal(map[string]any{"name": s, "tags": []string{s, "x"}}), marshal(s))
	}
	for _, s := range []string{"a b", "yes", "1", "", "a\nb", "<<", "k: v", strings.Repeat("k", 129)} {
		out = append(out, marshal(map[string]any{s: 1}), marshal(map[string]any{s: []int{1, 2}}))
	}
	return append(out,
		`[0,-1,1.5,0.25,1e+21,1e-7,100000,1234567.5,9223372036854775807,18446744073709551615,100000000000000000000]`,
		`{"z":1,"a":{"b":[1,{"c":[],"d":{}},[[1,2],[]],{"e":{"f":null,"g":true},"h":[false]}]},"m":{}}`,
		`[{"id":"a","run":"x\ny\n"},{"id":"b","items":[{"n":1}]}]`,
		`{}`, `[]`, `null`, `12`, `"root"`, `{"a":{"b":{"c":"d\ne"}}}`,
	)
}

func encodeAs(t *testing.T, value, header string, indent int, flow bool) string {
	t.Helper()
	dec := json.NewDecoder(strings.NewReader(value))
	dec.UseNumber()
	node, err := jsonNode(dec)
	if err != nil {
		t.Fatal(err)
	}
	if flow {
		node.Style = yaml.FlowStyle
	}
	var out bytes.Buffer
	if header != "" {
		for _, line := range strings.Split(strings.TrimRight(header, "\n"), "\n") {
			out.WriteString("# " + line + "\n")
		}
	}
	enc := yaml.NewEncoder(&out)
	enc.SetIndent(indent)
	if err := enc.Encode(node); err != nil {
		t.Fatal(err)
	}
	if err := enc.Close(); err != nil {
		t.Fatal(err)
	}
	return out.String()
}

func renderedAnswers(t *testing.T) []rendered {
	var out []rendered
	for _, v := range recordedValues(t) {
		for _, c := range []rendered{{Indent: 2}, {Indent: 4}, {Indent: 2, Flow: true}} {
			c.Value = v
			c.YAML = encodeAs(t, v, "", c.Indent, c.Flow)
			// yaml.v3 writes a wrong indent hint for some block scalars at indent 4, which no
			// reader accepts: the port writes the right one instead.
			if yaml.Unmarshal([]byte(c.YAML), new(any)) == nil {
				out = append(out, c)
			}
		}
	}
	header := rendered{Value: `{"a":1}`, Header: "Kira test.\nSecond line.\n", Indent: 2}
	got, err := RenderYAML(json.RawMessage(header.Value), header.Header)
	if err != nil {
		t.Fatal(err)
	}
	header.YAML = string(got)
	return append(out, header)
}

func scalarAnswers(t *testing.T) []scalarAnswer {
	t.Helper()
	spellings := append([]string{
		"!!str 1", "'1'", `"1"`, "!!int 5", "!!float 5", "!!bool true", "!custom x", "0777", "0_7", "-0b10", "-0o7", "-0x1F",
		"1.5e+3", "1e400", "18446744073709551615", "18446744073709551616", "-9223372036854775809", "1_0.5", "12345678.0",
		"-0", "+.5", ".Inf", "|\n  a", ">\n  a\n  b",
	}, recordedStrings...)
	var out []scalarAnswer
	for _, s := range spellings {
		doc, prob := parseNode([]byte("k: " + s))
		if prob != nil || len(doc.Content) != 1 || doc.Content[0].Kind != yaml.MappingNode || len(doc.Content[0].Content) != 2 {
			continue
		}
		n := doc.Content[0].Content[1]
		if n.Kind != yaml.ScalarNode {
			continue
		}
		raw, err := json.Marshal(scalar(n))
		if err != nil {
			t.Fatal(err)
		}
		out = append(out, scalarAnswer{Text: "k: " + s, Tag: n.ShortTag(), JSON: string(raw)})
	}
	return out
}

func problemAnswers(t *testing.T) []problemAnswer {
	t.Helper()
	decode := probeDecode(t)
	ok := "name: a\ntarget:\n  url: x\n"
	var out []problemAnswer
	for _, src := range []string{
		"name: a\ntarget:\n  headers: {}\n",
		"name: a\ntarget:\n  url: x\n  headers:\n    a: 1\n",
		ok + "tags:\n  - ok\n  - BAD\n",
		ok + "bogus: 1\n",
		ok + "retries: 9\n",
		ok + "retries: -1\n",
		ok + "retries: 1.5\n",
		ok + "retries: one\n",
		ok + "mode: wild\n",
		"name: ''\ntarget:\n  url: x\n",
		ok + "tags: x\n",
		"name: &n a\ntarget:\n  url: x\n",
		"name: a\ntarget: &t\n  url: x\ncopy: *t\n",
		"name: a\ntarget:\n  <<: {url: x}\n",
		ok + "1: x\n",
		ok + "? [a]\n: 1\n",
		"- a\n",
		"",
		"# only\n",
		"just text\n",
		"name: a\ntarget:\n  url: ${bad name}\n",
		"name: a\ntarget:\n  url: ${HOST\n",
		"name: a\ntarget:\n  url: é ${1}\n",
		"name: a\ntarget:\n  url: x\n  headers:\n    auth: Bearer abc123\n",
		"name: a\n  bad: [\n",
	} {
		_, p := decode("probe.yaml", []byte(src))
		if p == nil {
			t.Fatalf("%q accepted", src)
		}
		out = append(out, problemAnswer{Source: src, Line: p.Line, Path: p.Path, Message: p.Message})
	}
	return out
}

func TestRecordedAnswers(t *testing.T) {
	copied, err := os.ReadFile(filepath.Join(recordedDir, "probe.schema.json"))
	if err != nil || !bytes.Equal(copied, probeSchema) {
		t.Errorf("probe.schema.json differs from the copy here (%v)", err)
	}
	for name, answers := range map[string]any{
		"render.json":   renderedAnswers(t),
		"scalars.json":  scalarAnswers(t),
		"problems.json": problemAnswers(t),
	} {
		var out bytes.Buffer
		enc := json.NewEncoder(&out)
		enc.SetEscapeHTML(false)
		enc.SetIndent("", "  ")
		if err := enc.Encode(answers); err != nil {
			t.Fatal(err)
		}
		path := filepath.Join(recordedDir, name)
		if *update {
			if err := os.MkdirAll(recordedDir, 0o755); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(path, out.Bytes(), 0o644); err != nil {
				t.Fatal(err)
			}
			continue
		}
		have, err := os.ReadFile(path)
		if err != nil || !bytes.Equal(have, out.Bytes()) {
			t.Errorf("%s is stale, rerun with -update (%v)", name, err)
		}
	}
}
