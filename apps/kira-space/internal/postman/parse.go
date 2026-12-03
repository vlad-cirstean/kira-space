// parse.go turns a Postman Collection v2.1 file into a Tree, lenient on read and strict on write. Real files routinely fail Postman's own schema, so it never validates: it decodes the members it models and keeps every other byte.

package postman

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// builderMethods is the seven methods the request builder can show (HTTP_METHODS in packages/shared/domain/http.ts).
var builderMethods = map[string]bool{
	"GET": true, "POST": true, "PUT": true, "PATCH": true, "DELETE": true,
	"HEAD": true, "OPTIONS": true,
}

// maxCollectionBytes bounds Parse's io.ReadAll; 64 MiB is far above any real export.
const maxCollectionBytes = 64 << 20

// Parse reads one collection. It refuses only an oversized file, a non-object or info-less document, and the version gate; everything else degrades and is reported.
func Parse(r io.Reader) (*Tree, error) {
	doc, err := readDocument(r)
	if err != nil {
		return nil, err
	}
	return parseCollection(unwrapAPIDocument(doc))
}

// readDocument reads one bounded JSON object, the shared first step of Parse and ParseFile.
func readDocument(r io.Reader) (map[string]json.RawMessage, error) {
	limited := io.LimitReader(r, maxCollectionBytes+1)
	data, err := io.ReadAll(limited)
	if err != nil {
		return nil, fmt.Errorf("postman: read: %w", err)
	}
	if len(data) > maxCollectionBytes {
		return nil, fmt.Errorf("postman: collection file is larger than %d bytes", maxCollectionBytes)
	}
	var doc map[string]json.RawMessage
	if err := json.Unmarshal(data, &doc); err != nil {
		return nil, fmt.Errorf("postman: not a JSON object: %w", err)
	}
	return doc, nil
}

func parseCollection(doc map[string]json.RawMessage) (*Tree, error) {
	info := decodeObject(doc["info"])
	if info == nil {
		return nil, fmt.Errorf("postman: not a Postman collection: no info block")
	}
	if err := checkSchemaVersion(info); err != nil {
		return nil, err
	}

	name, _ := decodeString(info["name"])
	if strings.TrimSpace(name) == "" {
		name = "Imported collection"
	}

	// Origin keeps everything except `item` (rows) and `info.name` (a column).
	origin := cloneOrigin(doc)
	delete(origin, "item")
	infoOrigin := cloneOrigin(info)
	delete(infoOrigin, "name")
	origin["info"] = mustRaw(infoOrigin)
	// Collection `auth` is inert; strip it here so the plaintext never reaches origin_json in storage.
	delete(origin, "auth")

	tree := &Tree{Name: name, Origin: origin, Report: Report{Warnings: map[string]int{}}}
	// The collection level promotes `variable`, so only scripts and auth count as inert here.
	countScriptsAndAuth(doc, &tree.Report)
	var counts variableCounts
	tree.Variables, counts = decodeVariables(doc["variable"])
	delete(tree.Origin, "variable")
	if len(tree.Variables) > 0 {
		tree.Report.warnN(WarnVariablesImported, len(tree.Variables))
	}
	if counts.Disabled > 0 {
		tree.Report.warnN(WarnDisabledVariables, counts.Disabled)
	}
	if counts.Empty > 0 {
		tree.Report.warnN(WarnEmptyValues, counts.Empty)
	}
	if counts.Unnamed > 0 {
		tree.Report.warnN(WarnUnnamedVariables, counts.Unnamed)
	}
	if raw := doc["item"]; len(raw) > 0 && raw[0] == '[' {
		dec := json.NewDecoder(bytes.NewReader(raw))
		if _, err := dec.Token(); err != nil { // opening '['
			return nil, fmt.Errorf("postman: decode items: %w", err)
		}
		nodes, err := decodeItems(dec, 1)
		if err != nil {
			return nil, err
		}
		walkItems(nodes, RootParent, tree)
	}
	return tree, nil
}

// VariableValue renders a Postman variable `value` as text.
func VariableValue(raw json.RawMessage) string {
	if s, ok := decodeScalarString(raw); ok {
		return s
	}
	if len(raw) == 0 || (raw[0] != '{' && raw[0] != '[') {
		return ""
	}
	var buf bytes.Buffer
	if err := json.Compact(&buf, raw); err != nil {
		return ""
	}
	return buf.String()
}

// decodeVariableEntry decodes one collection `variable[]` or environment `values[]` entry. A non-scalar or empty key becomes `unnamed_<n>`, numbered per array; a disabled entry consumes no number.
func decodeVariableEntry(obj map[string]json.RawMessage, unnamed *unnamedKeys) (v Variable, disabled bool) {
	if enabled, has := decodeBool(obj["enabled"]); has && !enabled {
		disabled = true
	}
	if off, has := decodeBool(obj["disabled"]); has && off {
		disabled = true
	}
	if disabled {
		return Variable{}, true
	}
	name, isScalar := decodeScalarString(obj["key"])
	if !isScalar || name == "" {
		name = unnamed.next()
	}
	typ, _ := decodeString(obj["type"])
	return Variable{
		Name: name, Value: VariableValue(obj["value"]), Secret: typ == "secret", Type: typ,
		Description: decodeDescription(obj["description"]),
	}, false
}

// unnamedKeys hands out one array's generated keys; taken holds its real keys so none collide.
type unnamedKeys struct {
	taken map[string]bool
	n     int // last number tried
	count int // keys handed out
}

func newUnnamedKeys(entries []json.RawMessage) *unnamedKeys {
	u := &unnamedKeys{taken: map[string]bool{}}
	for _, entry := range entries {
		obj := decodeObject(entry)
		if obj == nil {
			continue
		}
		if name, ok := decodeScalarString(obj["key"]); ok && name != "" {
			u.taken[name] = true
		}
	}
	return u
}

func (u *unnamedKeys) next() string {
	u.count++
	for {
		u.n++
		if name := fmt.Sprintf("unnamed_%d", u.n); !u.taken[name] {
			return name
		}
	}
}

// DecodeVariables is decodeVariables for storage's legacy promotion; ok is false when raw is not a JSON array.
func DecodeVariables(raw json.RawMessage) (vars []Variable, ok bool) {
	if t := bytes.TrimSpace(raw); len(t) == 0 || t[0] != '[' {
		return nil, false
	}
	vars, _ = decodeVariables(raw)
	return vars, true
}

// variableCounts is what decodeVariables counted besides the imported entries.
type variableCounts struct {
	Disabled int // skipped: Postman marks them disabled
	Empty    int // imported with value ""
	Unnamed  int // imported under a generated unnamed_<n> key
}

// decodeVariables decodes a collection `variable[]` array; disabled entries are skipped and counted.
func decodeVariables(raw json.RawMessage) (vars []Variable, counts variableCounts) {
	vars = []Variable{}
	entries := decodeArray(raw)
	unnamed := newUnnamedKeys(entries)
	for _, entry := range entries {
		obj := decodeObject(entry)
		if obj == nil {
			continue
		}
		v, off := decodeVariableEntry(obj, unnamed)
		if off {
			counts.Disabled++
			continue
		}
		if v.Value == "" {
			counts.Empty++
		}
		vars = append(vars, v)
	}
	counts.Unnamed = unnamed.count
	return vars, counts
}

// checkSchemaVersion parses v2.1 and an absent or unrecognised `info.schema`, and refuses an explicit v2.0.0 or v1. v2.0's string-only `url` would need a second translation table.
func checkSchemaVersion(info map[string]json.RawMessage) error {
	schema, _ := decodeString(info["schema"])
	if schema == "" || strings.Contains(schema, "v2.1") {
		return nil
	}
	switch {
	case strings.Contains(schema, "v2.0"):
		return fmt.Errorf("postman: this is a Collection v2.0.0 file; only v2.1 is supported — re-export it from Postman as Collection v2.1")
	case strings.Contains(schema, "v1.0"), strings.Contains(schema, "/v1/"):
		return fmt.Errorf("postman: this is a Collection v1 file; only v2.1 is supported — convert it in Postman first, then export it as Collection v2.1")
	}
	return nil
}

// maxFolderDepth bounds folder nesting.
const maxFolderDepth = 64

// itemNode is one decoded item[] entry; members holds all but `item`, decoded into children in the same pass to avoid O(depth x size) copying.
type itemNode struct {
	members   map[string]json.RawMessage
	hasItem   bool
	children  []itemNode
	malformed bool // entry is not a JSON object
}

// decodeItems streams one item[] array in a single pass; depth is its folder nesting.
func decodeItems(dec *json.Decoder, depth int) ([]itemNode, error) {
	if depth > maxFolderDepth {
		return nil, fmt.Errorf("postman: folders are nested deeper than %d levels", maxFolderDepth)
	}
	nodes := []itemNode{}
	for dec.More() {
		tok, err := dec.Token()
		if err != nil {
			return nil, fmt.Errorf("postman: decode items: %w", err)
		}
		d, isDelim := tok.(json.Delim)
		if isDelim && d == '{' {
			node, err := decodeItemObject(dec, depth)
			if err != nil {
				return nil, err
			}
			nodes = append(nodes, node)
			continue
		}
		if isDelim {
			if err := skipNested(dec); err != nil {
				return nil, err
			}
		}
		nodes = append(nodes, itemNode{malformed: true})
	}
	if _, err := dec.Token(); err != nil { // closing ']'
		return nil, fmt.Errorf("postman: decode items: %w", err)
	}
	return nodes, nil
}

// decodeItemObject reads one item's members (its '{' already consumed).
func decodeItemObject(dec *json.Decoder, depth int) (itemNode, error) {
	node := itemNode{members: map[string]json.RawMessage{}}
	for dec.More() {
		keyTok, err := dec.Token()
		if err != nil {
			return node, fmt.Errorf("postman: decode items: %w", err)
		}
		key, _ := keyTok.(string)
		if key != "item" {
			var raw json.RawMessage
			if err := dec.Decode(&raw); err != nil {
				return node, fmt.Errorf("postman: decode items: %w", err)
			}
			node.members[key] = raw
			continue
		}
		node.hasItem, node.children = true, nil
		if node.children, err = decodeItemMember(dec, depth); err != nil {
			return node, err
		}
	}
	if _, err := dec.Token(); err != nil { // closing '}'
		return node, fmt.Errorf("postman: decode items: %w", err)
	}
	return node, nil
}

// decodeItemMember reads an `item` member's value: an array becomes children, anything else is
// consumed and dropped (the folder keeps no children).
func decodeItemMember(dec *json.Decoder, depth int) ([]itemNode, error) {
	tok, err := dec.Token()
	if err != nil {
		return nil, fmt.Errorf("postman: decode items: %w", err)
	}
	d, isDelim := tok.(json.Delim)
	switch {
	case isDelim && d == '[':
		return decodeItems(dec, depth+1)
	case isDelim:
		return nil, skipNested(dec)
	}
	return nil, nil
}

// skipNested consumes tokens up to the close of the container whose opener was just read.
func skipNested(dec *json.Decoder) error {
	for level := 1; level > 0; {
		tok, err := dec.Token()
		if err != nil {
			return fmt.Errorf("postman: decode items: %w", err)
		}
		if d, ok := tok.(json.Delim); ok {
			if d == '[' || d == '{' {
				level++
			} else {
				level--
			}
		}
	}
	return nil
}

// walkItems walks depth-first in document order; sort_order is the index within the parent's item[].
func walkItems(nodes []itemNode, parent int, t *Tree) {
	order := 0
	for _, node := range nodes {
		obj := node.members
		if node.malformed {
			t.Report.warn(WarnMalformedItem)
			continue
		}
		isFolder := node.hasItem
		if _, isRequest := obj["request"]; !isFolder && !isRequest {
			// Neither member: a request with defaults (importRequest handles a nil member).
			t.Report.warn(WarnMissingRequest)
		}

		origin := cloneOrigin(obj)
		// Folder/item `auth` and secret `variable[]` values are inert but would sit unencrypted in origin_json, so strip them.
		stripSensitiveOrigin(origin)
		if raw, ok := origin["request"]; ok {
			origin["request"] = stripRequestAuthOrigin(raw)
		}
		// A saved example repeats its request, auth included, in `originalRequest`.
		if raw, ok := origin["response"]; ok {
			origin["response"] = stripResponseAuthOrigin(raw)
		}
		name, hasName := decodeString(obj["name"])
		idx := len(t.Items)

		if isFolder {
			// Both members present: `item` wins and `request` survives in origin, so export re-emits it.
			if !hasName || strings.TrimSpace(name) == "" {
				name = "New Folder"
			}
			t.Items = append(t.Items, Item{
				Parent: parent, Kind: KindFolder, Name: name, Order: order, Origin: origin,
			})
			t.Report.Folders++
			countInertMembers(obj, &t.Report)
			walkItems(node.children, idx, t)
		} else {
			request := importRequest(obj["request"], &t.Report)
			if !hasName || strings.TrimSpace(name) == "" {
				name = defaultRequestName(request.URL)
			}
			t.Items = append(t.Items, Item{
				Parent: parent, Kind: KindRequest, Name: name, Order: order,
				Request: request, Origin: origin,
			})
			t.Report.Requests++
			countInertMembers(obj, &t.Report)
		}
		order++
	}
}

// countScriptsAndAuth reports scripts and auth blocks once, at any level; both are kept verbatim and never run.
func countScriptsAndAuth(obj map[string]json.RawMessage, rep *Report) {
	if events := decodeArray(obj["event"]); len(events) > 0 {
		rep.warnN(WarnScriptsInert, len(events))
	}
	if auth := decodeObject(obj["auth"]); auth != nil {
		rep.warn(WarnAuthInert)
	}
}

// countInertMembers is the report half for folder and item levels, where variables stay inert.
func countInertMembers(obj map[string]json.RawMessage, rep *Report) {
	countScriptsAndAuth(obj, rep)
	if vars := decodeArray(obj["variable"]); len(vars) > 0 {
		rep.warnN(WarnVariablesInert, len(vars))
	}
}

// stripSensitiveOrigin strips a folder or item's origin clone; Parse strips the collection's inline.
func stripSensitiveOrigin(origin map[string]json.RawMessage) {
	delete(origin, "auth")
	if raw, ok := origin["variable"]; ok {
		if blanked, changed := blankSecretVariableValues(raw); changed {
			origin["variable"] = blanked
		}
	}
}

// stripRequestAuthOrigin strips a request item's nested `request.auth`, which is a raw member rather than a map.
func stripRequestAuthOrigin(raw json.RawMessage) json.RawMessage {
	obj := decodeObject(raw)
	if obj == nil {
		return raw
	}
	if _, ok := obj["auth"]; !ok {
		return raw
	}
	clone := cloneOrigin(obj)
	delete(clone, "auth")
	return mustRaw(clone)
}

// stripResponseAuthOrigin removes `auth` from each saved example's `originalRequest`. raw is
// returned byte for byte when nothing needed stripping.
func stripResponseAuthOrigin(raw json.RawMessage) json.RawMessage {
	arr := decodeArray(raw)
	if arr == nil {
		return raw
	}
	changed := false
	for i, entry := range arr {
		obj := decodeObject(entry)
		orig, ok := obj["originalRequest"]
		if !ok {
			continue
		}
		stripped := stripRequestAuthOrigin(orig)
		if bytes.Equal(stripped, orig) {
			continue
		}
		clone := cloneOrigin(obj)
		clone["originalRequest"] = stripped
		arr[i] = mustRaw(clone)
		changed = true
	}
	if !changed {
		return raw
	}
	return mustRaw(arr)
}

// blankSecretVariableValues blanks `value` of every "secret" entry, matching buildVariables' export blank (folder and item secrets are never promoted). raw is returned as-is when nothing changed.
func blankSecretVariableValues(raw json.RawMessage) (blanked json.RawMessage, changed bool) {
	arr := decodeArray(raw)
	if arr == nil {
		return raw, false
	}
	out := make([]json.RawMessage, len(arr))
	for i, entry := range arr {
		obj := decodeObject(entry)
		typ, _ := decodeString(obj["type"])
		if obj == nil || typ != "secret" {
			out[i] = entry
			continue
		}
		changed = true
		clone := cloneOrigin(obj)
		clone["value"] = mustRaw("")
		out[i] = mustRaw(clone)
	}
	if !changed {
		return raw, false
	}
	return mustRaw(out), true
}

// defaultRequestName is the one place import adds a member the file lacked.
func defaultRequestName(url string) string {
	trimmed := strings.TrimSpace(url)
	if trimmed == "" {
		return "Untitled request"
	}
	base := Split(trimmed).Base
	if i := strings.Index(base, "://"); i >= 0 {
		base = base[i+3:]
	}
	if i := strings.Index(base, "/"); i >= 0 && i+1 < len(base) {
		return base[i:]
	}
	return base
}

// importRequest handles `request` as oneOf [object, string]; a string is the URL with method GET.
func importRequest(raw json.RawMessage, rep *Report) model.SavedRequest {
	out := model.SavedRequest{Method: "GET", Headers: []model.SavedHeader{}, ParamDescriptions: map[string]string{}}
	defaultBody().applyTo(&out)

	if url, ok := decodeString(raw); ok {
		out.URL = url
		rewriteRequestAliases(&out)
		return out
	}
	obj := decodeObject(raw)
	if obj == nil {
		return out
	}
	if method, ok := decodeString(obj["method"]); ok && method != "" {
		// Verbatim, so an untouched export re-emits the same bytes.
		out.Method = method
		if !builderMethods[strings.ToUpper(method)] && rep != nil {
			rep.warn(WarnUnsupportedMethod)
		}
	}
	out.URL = ImportURL(obj["url"])
	// A param's description arrives only via url.query; this app's storage has no params array.
	out.ParamDescriptions = ImportParamDescriptions(obj["url"])
	out.Headers = importHeaders(obj["header"])
	importBody(obj["body"], rep).applyTo(&out)
	// One pass over the assembled request.
	rewriteRequestAliases(&out)
	return out
}

// importHeaders handles `header` as oneOf [header-list, string]; the string is a raw "A: 1\nB: 2" block.
func importHeaders(raw json.RawMessage) []model.SavedHeader {
	out := []model.SavedHeader{}
	if block, ok := decodeString(raw); ok {
		for _, line := range strings.Split(block, "\n") {
			line = strings.TrimSpace(line)
			if line == "" {
				continue
			}
			name, value, found := strings.Cut(line, ":")
			if !found {
				continue
			}
			out = append(out, model.SavedHeader{
				Name: strings.TrimSpace(name), Value: strings.TrimSpace(value), Enabled: true,
			})
		}
		return out
	}
	// `value` is routinely absent; importKeyValueRows imports a valueless row as empty, not dropped.
	return append(out, importKeyValueRows(raw)...)
}
