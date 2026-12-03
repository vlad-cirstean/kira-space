// write.go turns a Tree back into a Collection v2.1 file. Per request item, start from origin and set `name`; for each of `url`,
// `header` and `body`, re-emit the origin member byte-identically when re-importing it yields what is stored, else write a fresh one.
// `method` is always written from the stored request. The rule is `import(origin.X) == stored.X ? origin.X : build(stored.X)`.

package postman

import (
	"encoding/json"
	"fmt"
	"io"
	"maps"
	"sort"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Write emits t as a v2.1 collection through json.Encoder with SetEscapeHTML(false), as internal/ipcfixture/write.go does:
// Go's default would mangle HTML or {{var}} characters in a way that reads as corruption in a diff.
func Write(w io.Writer, t *Tree) error {
	doc := cloneOrigin(t.Origin)
	delete(doc, "item")

	info := decodeObject(doc["info"])
	if info == nil {
		info = map[string]json.RawMessage{}
	} else {
		info = cloneOrigin(info)
	}
	info["name"] = mustRaw(t.Name)
	// The one info member never re-emitted from origin: the file written is v2.1 by construction.
	info["schema"] = mustRaw(SchemaURL)
	doc["info"] = mustRaw(info)
	doc["item"] = buildItems(t, RootParent)
	// `variable` is the exporter's fourth owned member: the rows are the collection's variables, and origin no longer carries it.
	if len(t.Variables) > 0 {
		doc["variable"] = buildVariables(t.Variables)
	} else {
		delete(doc, "variable")
	}

	enc := json.NewEncoder(w)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "\t")
	if err := enc.Encode(doc); err != nil {
		return fmt.Errorf("postman: write: %w", err)
	}
	return nil
}

// buildItems rebuilds one `item[]` array from the flat list ordered by Order, the exact inverse of walkItems.
func buildItems(t *Tree, parent int) json.RawMessage {
	indices := []int{}
	for i, item := range t.Items {
		if item.Parent == parent && item.Protocol != "grpc" {
			indices = append(indices, i)
		}
	}
	sort.SliceStable(indices, func(a, b int) bool {
		return t.Items[indices[a]].Order < t.Items[indices[b]].Order
	})
	out := make([]json.RawMessage, 0, len(indices))
	for _, i := range indices {
		out = append(out, buildItem(t, i))
	}
	return mustRaw(out)
}

func buildItem(t *Tree, idx int) json.RawMessage {
	item := t.Items[idx]
	obj := cloneOrigin(item.Origin)
	obj["name"] = mustRaw(item.Name)
	if item.Kind == KindFolder {
		obj["item"] = buildItems(t, idx)
	} else {
		delete(obj, "item")
		obj["request"] = buildRequest(obj["request"], item.Request)
	}
	return mustRaw(obj)
}

// importedOriginForCompare re-imports origin through importRequest so its alias rewrite ({{$guid}} -> {{fake.string.uuid}})
// runs before comparing with the stored, rewritten model; both callers share this baseline.
func importedOriginForCompare(origin json.RawMessage) model.SavedRequest {
	return importRequest(origin, nil)
}

// buildRequest applies the per-member rule.
func buildRequest(origin json.RawMessage, saved model.SavedRequest) json.RawMessage {
	if _, isString := decodeString(origin); isString {
		if requestEqual(importRequest(origin, nil), saved) {
			return origin
		}
		origin = nil
	}
	members := decodeObject(origin)
	out := map[string]json.RawMessage{}
	if members != nil {
		out = cloneOrigin(members)
	}

	// method needs no origin path: writing it unconditionally removes a comparison.
	out["method"] = mustRaw(saved.Method)

	imported := importedOriginForCompare(origin)

	// A param description can change with the URL string untouched, so the origin `url` member is rebuilt on either change.
	urlChanged := imported.URL != saved.URL
	descriptionsChanged := !maps.Equal(imported.ParamDescriptions, saved.ParamDescriptions)
	if urlChanged || descriptionsChanged {
		if saved.URL == "" {
			delete(out, "url")
		} else {
			out["url"] = mustRaw(BuildWithDescriptions(saved.URL, saved.ParamDescriptions))
		}
	}

	if !headersEqual(imported.Headers, saved.Headers) {
		if len(saved.Headers) == 0 {
			delete(out, "header")
		} else {
			out["header"] = buildHeaders(saved.Headers)
		}
	}

	if !bodyEqual(bodyOf(imported), bodyOf(saved)) {
		if built := buildBody(bodyOf(saved)); built != nil {
			out["body"] = built
		} else {
			delete(out, "body")
		}
	}

	return mustRaw(out)
}

// buildVariables emits `[{key, value, type?}]`; a secret's `value` is always "" in the file (the DB CHECK constraint also
// reads "" for a secret row); `type` is "secret" for a secret, else the original string.
func buildVariables(vars []Variable) json.RawMessage {
	rows := make([]map[string]any, 0, len(vars))
	for _, v := range vars {
		row := map[string]any{"key": v.Name}
		switch {
		case v.Secret:
			row["value"] = ""
			row["type"] = "secret"
		default:
			row["value"] = v.Value
			if v.Type != "" {
				row["type"] = v.Type
			}
		}
		// A description is re-emitted as a plain string when non-empty, whatever shape it arrived in (an object's "content"
		// becomes that string); round-tripping an opaque object through an editable column is not honest.
		if v.Description != "" {
			row["description"] = v.Description
		}
		rows = append(rows, row)
	}
	return mustRaw(rows)
}

func buildHeaders(headers []model.SavedHeader) json.RawMessage {
	rows := make([]map[string]any, 0, len(headers))
	for _, h := range headers {
		row := map[string]any{"key": h.Name, "value": h.Value}
		if !h.Enabled {
			row["disabled"] = true
		}
		// buildVariables' own rule above — a plain string, only when non-empty.
		if h.Description != "" {
			row["description"] = h.Description
		}
		rows = append(rows, row)
	}
	return mustRaw(rows)
}

// ShedOrigin is called by CollectionsRepo.SaveRequest: it deletes each member the user changed from origin, so an edited
// request carries no stale duplicate and export's rule takes the `else` branch.
func ShedOrigin(origin map[string]json.RawMessage, saved model.SavedRequest) map[string]json.RawMessage {
	out := cloneOrigin(origin)
	raw, ok := out["request"]
	if !ok {
		return out
	}
	if _, isString := decodeString(raw); isString {
		if !requestEqual(importRequest(raw, nil), saved) {
			delete(out, "request")
		}
		return out
	}
	members := decodeObject(raw)
	if members == nil {
		return out
	}
	request := cloneOrigin(members)
	imported := importedOriginForCompare(raw)
	// A param description can change with the URL untouched (see buildRequest), so the origin url member is shed on either change.
	if imported.URL != saved.URL ||
		!maps.Equal(imported.ParamDescriptions, saved.ParamDescriptions) {
		delete(request, "url")
	}
	if !headersEqual(imported.Headers, saved.Headers) {
		delete(request, "header")
	}
	if !bodyEqual(bodyOf(imported), bodyOf(saved)) {
		delete(request, "body")
	}
	out["request"] = mustRaw(request)
	return out
}

// ---- the comparisons the rule is made of ----
// Each compares only what Postman carries; re-picking a file (FileName/FileSize) must not rewrite an untouched `formdata`.

func requestEqual(a, b model.SavedRequest) bool {
	return a.Method == b.Method && a.URL == b.URL &&
		headersEqual(a.Headers, b.Headers) && bodyEqual(bodyOf(a), bodyOf(b)) &&
		maps.Equal(a.ParamDescriptions, b.ParamDescriptions)
}

func headersEqual(a, b []model.SavedHeader) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

func bodyEqual(a, b savedBody) bool {
	if a.BodyMode != b.BodyMode {
		return false
	}
	switch a.BodyMode {
	case "raw":
		return a.Body == b.Body
	case "code":
		return a.Code == b.Code && a.CodeLanguage == b.CodeLanguage
	case "urlencoded":
		return fieldsEqual(a.URLEncoded, b.URLEncoded)
	case "formdata":
		return formFieldsEqual(a.FormData, b.FormData)
	case "file":
		return filePathOf(a.BinaryFile) == filePathOf(b.BinaryFile)
	}
	return true
}

func fieldsEqual(a, b []model.SavedField) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

func formFieldsEqual(a, b []model.SavedFormField) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		x, y := a[i], b[i]
		if x.Name != y.Name || x.Kind != y.Kind || x.Value != y.Value ||
			x.Path != y.Path || x.ContentType != y.ContentType || x.Enabled != y.Enabled {
			return false
		}
	}
	return true
}

func filePathOf(f *model.SavedFile) string {
	if f == nil {
		return ""
	}
	return f.Path
}
