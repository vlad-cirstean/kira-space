package model_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

type request struct {
	Name   string                `json:"name"`
	Cursor model.PageCursor      `json:"cursor"`
	Sort   *model.SortSpec       `json:"sort"`
	Ops    []model.MutationRowOp `json:"ops"`
	ByID   map[string]*model.SortSpec
}

func TestStrict(t *testing.T) {
	const cursor = `"cursor":{"mode":"offset","offset":1}`
	for name, tc := range map[string]struct {
		in string
		ok bool
	}{
		"known":                {`{"name":"a",` + cursor + `,"sort":{"kind":"structured","terms":[{"column":"a","direction":"asc"}]},"ops":[{"kind":"insert","values":{"any":"x"}}]}`, true},
		"null sort":            {`{` + cursor + `,"sort":null}`, true},
		"top level":            {`{"nope":1,` + cursor + `}`, false},
		"trailing":             {`{` + cursor + `} {}`, false},
		"other cursor arm":     {`{"cursor":{"mode":"offset","offset":1,"token":"x"}}`, false},
		"other sort arm":       {`{` + cursor + `,"sort":{"kind":"text","text":"a","terms":[]}}`, false},
		"unknown in sort term": {`{` + cursor + `,"sort":{"kind":"structured","terms":[{"column":"a","nope":1}]}}`, false},
		"unknown in op":        {`{` + cursor + `,"ops":[{"kind":"insert","values":{},"key":{}}]}`, false},
		"in a map":             {`{` + cursor + `,"ByID":{"x":{"kind":"text","text":"a","nope":1}}}`, false},
		"other case":           {`{` + cursor + `,"SORT":{"kind":"text","text":"a","nope":1}}`, false},
	} {
		var out request
		if err := jsonx.Strict([]byte(tc.in), &out); (err == nil) != tc.ok {
			t.Errorf("%s: err = %v, want ok %v", name, err, tc.ok)
		}
	}
}
