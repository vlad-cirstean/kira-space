// body.go translates bodies both ways. Postman has one `raw` mode with an options.raw.language sub-field plus `graphql`;
// this app has none|raw|code|urlencoded|formdata|file: `raw` is plain text, `code` holds the other four languages via codeLanguage.

package postman

import (
	"encoding/json"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// postmanCodeLanguages is a map[string]bool literal read as text by tests/unit/go-ts-vocabulary-parity.spec.ts against
// CODE_LANGUAGES (http.ts): keep it a literal, or a TypeScript-added language would import as plain `raw` and stop exporting.
var postmanCodeLanguages = map[string]bool{
	"javascript": true, "json": true, "html": true, "xml": true,
}

// savedBody is the body half of a SavedRequest, the fields the unchanged-verbatim comparison covers, so import and comparison agree.
type savedBody struct {
	BodyMode     string
	Body         string
	Code         string
	CodeLanguage string
	URLEncoded   []model.SavedField
	FormData     []model.SavedFormField
	BinaryFile   *model.SavedFile
}

func (b savedBody) applyTo(r *model.SavedRequest) {
	r.BodyMode = b.BodyMode
	r.Body = b.Body
	r.Code = b.Code
	r.CodeLanguage = b.CodeLanguage
	r.URLEncoded = b.URLEncoded
	r.FormData = b.FormData
	r.BinaryFile = b.BinaryFile
}

func bodyOf(r model.SavedRequest) savedBody {
	return savedBody{
		BodyMode:     r.BodyMode,
		Body:         r.Body,
		Code:         r.Code,
		CodeLanguage: r.CodeLanguage,
		URLEncoded:   r.URLEncoded,
		FormData:     r.FormData,
		BinaryFile:   r.BinaryFile,
	}
}

// defaultBody is what an absent, null or mode-less `body` imports as; codeLanguage defaults to 'json' like
// httpRequestTabStateSchema's field, so Validate() on a never-had-a-body request passes.
func defaultBody() savedBody {
	return savedBody{BodyMode: "none", CodeLanguage: "json", URLEncoded: []model.SavedField{}, FormData: []model.SavedFormField{}}
}

// importBody is the import half; rep is optional: Parse passes one to count warnings, the comparison passes nil so
// re-deriving a stored body does not re-report.
func importBody(raw json.RawMessage, rep *Report) savedBody {
	out := defaultBody()
	obj := decodeObject(raw)
	if obj == nil {
		return out
	}
	if disabled, ok := decodeBool(obj["disabled"]); ok && disabled && rep != nil {
		rep.warn(WarnDisabledBody)
	}
	mode, _ := decodeString(obj["mode"])
	switch mode {
	case "raw":
		text, _ := decodeString(obj["raw"])
		language := rawLanguage(obj["options"])
		if postmanCodeLanguages[language] {
			out.BodyMode, out.Code, out.CodeLanguage = "code", text, language
			return out
		}
		// Absent, "text", or an unrecognised value: `options` is untyped in the schema, so the
		// value is free-form and must degrade rather than fail.
		out.BodyMode, out.Body = "raw", text
		return out
	case "urlencoded":
		out.BodyMode, out.URLEncoded = "urlencoded", importURLEncoded(obj["urlencoded"])
		return out
	case "formdata":
		out.BodyMode, out.FormData = "formdata", importFormData(obj["formdata"], rep)
		return out
	case "file":
		out.BodyMode = "file"
		out.BinaryFile = importFileBody(obj["file"], rep)
		return out
	case "graphql":
		// Import as code·json with the GraphQL-over-HTTP envelope this app would send, so the request stays runnable. Untouched it
		// round-trips (re-emits mode:'graphql'); edited it exports as raw + json, as this app has no GraphQL mode.
		out.BodyMode, out.CodeLanguage = "code", "json"
		out.Code = graphqlEnvelope(obj["graphql"])
		if rep != nil {
			rep.warn(WarnGraphQLBody)
		}
		return out
	}
	return out
}

// rawLanguage reads options.raw.language — a documented Postman convention the published schema
// does not type at all, so it is a free-form string with five known values, never an enum.
func rawLanguage(raw json.RawMessage) string {
	options := decodeObject(raw)
	if options == nil {
		return ""
	}
	rawOpts := decodeObject(options["raw"])
	if rawOpts == nil {
		return ""
	}
	language, _ := decodeString(rawOpts["language"])
	return language
}

// importKeyValueRows decodes a Postman key/value array — the shared row shape a url-encoded body
// row and a header row both use (name/value/disabled/description) — into SavedHeader values.
func importKeyValueRows(raw json.RawMessage) []model.SavedHeader {
	out := []model.SavedHeader{}
	for _, entry := range decodeArray(raw) {
		row := decodeObject(entry)
		if row == nil {
			continue
		}
		key, _ := decodeScalarString(row["key"])
		value, _ := decodeScalarString(row["value"])
		disabled, _ := decodeBool(row["disabled"])
		description := decodeDescription(row["description"])
		out = append(out, model.SavedHeader{Name: key, Value: value, Enabled: !disabled, Description: description})
	}
	return out
}

func importURLEncoded(raw json.RawMessage) []model.SavedField {
	rows := importKeyValueRows(raw)
	out := make([]model.SavedField, len(rows))
	for i, row := range rows {
		out[i] = model.SavedField(row)
	}
	return out
}

func importFormData(raw json.RawMessage, rep *Report) []model.SavedFormField {
	out := []model.SavedFormField{}
	for _, entry := range decodeArray(raw) {
		row := decodeObject(entry)
		if row == nil {
			continue
		}
		key, _ := decodeScalarString(row["key"])
		contentType, _ := decodeScalarString(row["contentType"])
		disabled, _ := decodeBool(row["disabled"])
		description := decodeDescription(row["description"])
		kind, _ := decodeString(row["type"])
		if kind != "file" {
			// `type` is optional in the schema's anyOf; absent means text.
			value, _ := decodeScalarString(row["value"])
			out = append(out, model.SavedFormField{
				Name: key, Kind: "text", Value: value, ContentType: contentType, Enabled: !disabled,
				Description: description,
			})
			continue
		}
		paths := fileSources(row["src"])
		if len(paths) == 0 {
			// src: null shows "No file chosen", and prepareFormParts refuses the send legibly.
			paths = []string{""}
		}
		for _, path := range paths {
			// An imported src is attacker-controlled (the schema calls it a name, not a path): carrying it into Path would let a crafted
			// collection stream a local file (an SSH key) to a pasted URL on Send. The row stays in the "no file chosen" state, with
			// the name kept for display (FileName) until the user re-picks.
			if path != "" && rep != nil {
				rep.warn(WarnUnresolvedFile)
			}
			out = append(out, model.SavedFormField{
				Name: key, Kind: "file", Path: "", FileName: baseName(path),
				ContentType: contentType, Enabled: !disabled, Description: description,
			})
		}
	}
	return out
}

// fileSources handles formdata's `src` oneOf [string, null, array]: an array expands to N rows with the same key, lossless for
// sending and exporting (repeated formdata keys are legal); export re-emits the original array verbatim for an untouched body.
func fileSources(raw json.RawMessage) []string {
	if s, ok := decodeString(raw); ok {
		return []string{s}
	}
	entries := decodeArray(raw)
	if entries == nil {
		return nil
	}
	out := make([]string, 0, len(entries))
	for _, e := range entries {
		if s, ok := decodeString(e); ok {
			out = append(out, s)
		}
	}
	return out
}

// importFileBody handles `file` mode. A null src with only inline `content` writes no temp file (an app-created file with no
// owner, lifetime or cleanup); the content stays in origin and is reported unresolvable.
func importFileBody(raw json.RawMessage, rep *Report) *model.SavedFile {
	obj := decodeObject(raw)
	if obj == nil {
		return nil
	}
	src, ok := decodeString(obj["src"])
	if !ok || src == "" {
		if _, hasContent := decodeString(obj["content"]); hasContent && rep != nil {
			rep.warn(WarnInlineFileContent)
		}
		return nil
	}
	if rep != nil {
		rep.warn(WarnUnresolvedFile)
	}
	// As with formdata file rows, src is attacker-controlled: Path stays empty (the send path refuses it with "no file chosen")
	// until the user re-picks the file; Name is kept for display.
	return &model.SavedFile{Path: "", Name: baseName(src)}
}

// graphqlEnvelope builds `{"query":…,"variables":…,"operationName":…}` for a GraphQL-over-HTTP endpoint. The schema types `graphql`
// as a bare object; `variables` as an object is carried through, as a string parsed as JSON when valid, else kept as a JSON string.
func graphqlEnvelope(raw json.RawMessage) string {
	obj := decodeObject(raw)
	if obj == nil {
		return ""
	}
	envelope := map[string]json.RawMessage{}
	if query, ok := decodeString(obj["query"]); ok {
		envelope["query"] = mustRaw(query)
	}
	if name, ok := decodeString(obj["operationName"]); ok && name != "" {
		envelope["operationName"] = mustRaw(name)
	}
	if vars := obj["variables"]; len(vars) > 0 {
		if s, ok := decodeString(vars); ok {
			if json.Valid([]byte(s)) && strings.TrimSpace(s) != "" {
				envelope["variables"] = json.RawMessage(s)
			} else {
				envelope["variables"] = vars
			}
		} else if !isJSONNull(vars) {
			envelope["variables"] = vars
		}
	}
	if len(envelope) == 0 {
		return ""
	}
	encoded, err := json.MarshalIndent(envelope, "", "  ")
	if err != nil {
		return ""
	}
	return string(encoded)
}

func isJSONNull(raw json.RawMessage) bool {
	return strings.TrimSpace(string(raw)) == "null"
}

// baseName is filepath.Base over a value that may well have come off another machine's OS —
// a Windows-style backslash path is handled too, since filepath.Base on Linux would not.
func baseName(path string) string {
	if path == "" {
		return ""
	}
	if i := strings.LastIndexAny(path, `\`); i >= 0 && !strings.Contains(path, "/") {
		return path[i+1:]
	}
	return filepath.Base(path)
}

// buildBody is the export half, taken in the `else` branch (the body changed); a `none` body returns nil, omitting the member.
func buildBody(b savedBody) json.RawMessage {
	switch b.BodyMode {
	case "raw":
		// language:"text" is written explicitly rather than omitted, so a Postman import shows the
		// Text sub-selector instead of relying on a default this app does not control.
		return mustRaw(map[string]any{
			"mode":    "raw",
			"raw":     b.Body,
			"options": map[string]any{"raw": map[string]any{"language": "text"}},
		})
	case "code":
		language := b.CodeLanguage
		if !postmanCodeLanguages[language] {
			language = "text"
		}
		return mustRaw(map[string]any{
			"mode":    "raw",
			"raw":     b.Code,
			"options": map[string]any{"raw": map[string]any{"language": language}},
		})
	case "urlencoded":
		rows := make([]map[string]any, 0, len(b.URLEncoded))
		for _, f := range b.URLEncoded {
			row := map[string]any{"key": f.Name, "value": f.Value}
			// `disabled` is emitted only when true, matching the schema's own default: false.
			if !f.Enabled {
				row["disabled"] = true
			}
			if f.Description != "" {
				row["description"] = f.Description
			}
			rows = append(rows, row)
		}
		return mustRaw(map[string]any{"mode": "urlencoded", "urlencoded": rows})
	case "formdata":
		rows := make([]map[string]any, 0, len(b.FormData))
		for _, f := range b.FormData {
			row := map[string]any{"key": f.Name}
			if f.Kind == "file" {
				row["type"] = "file"
				// f.Path is a real absolute local path; exporting it verbatim disclosed the OS username, directory layout and often a client
				// name to whoever got the file, so export writes baseName.
				row["src"] = baseName(f.Path)
			} else {
				row["type"] = "text"
				row["value"] = f.Value
			}
			if f.ContentType != "" {
				row["contentType"] = f.ContentType
			}
			if !f.Enabled {
				row["disabled"] = true
			}
			if f.Description != "" {
				row["description"] = f.Description
			}
			rows = append(rows, row)
		}
		return mustRaw(map[string]any{"mode": "formdata", "formdata": rows})
	case "file":
		if b.BinaryFile == nil || b.BinaryFile.Path == "" {
			return mustRaw(map[string]any{"mode": "file", "file": map[string]any{"src": nil}})
		}
		return mustRaw(map[string]any{
			"mode": "file",
			"file": map[string]any{"src": baseName(b.BinaryFile.Path)},
		})
	}
	return nil
}
