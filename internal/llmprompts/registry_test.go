package llmprompts

import (
	"encoding/json"
	"reflect"
	"testing"
)

// The Rust registry reads block.json too: each typed example must be the one the file records.
func TestExamplesAreTheRecordedOnes(t *testing.T) {
	var file []struct {
		ID      ID             `json:"id"`
		Example map[string]any `json:"example"`
	}
	if err := json.Unmarshal(blockFile, &file); err != nil {
		t.Fatal(err)
	}
	known := map[ID]bool{}
	for _, e := range file {
		known[e.ID] = true
		example, ok := examples[e.ID]
		if !ok {
			example = NoVars{}
		}
		raw, err := json.Marshal(example)
		if err != nil {
			t.Fatal(err)
		}
		var got map[string]any
		if err := json.Unmarshal(raw, &got); err != nil {
			t.Fatal(err)
		}
		if !reflect.DeepEqual(got, e.Example) {
			t.Errorf("%s: typed example %s, block.json %v", e.ID, raw, e.Example)
		}
	}
	for id := range examples {
		if !known[id] {
			t.Errorf("%s: typed example of no entry of block.json", id)
		}
	}
}
