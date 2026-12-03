package execcmd

import (
	"encoding/json"
	"errors"
	"strings"
)

// Redacted replaces every secret value kubectl printed.
const Redacted = "<redacted>"

const lastApplied = "kubectl.kubernetes.io/last-applied-configuration"

// RedactSecrets replaces Secret values in kubectl JSON output: data, stringData and the last-applied annotation (values
// in clear) of any Secret or List item. Keys stay. Output that is not one JSON document is an error: the caller withholds it.
func RedactSecrets(body string) (string, error) {
	var doc any
	dec := json.NewDecoder(strings.NewReader(body))
	if err := dec.Decode(&doc); err != nil {
		return "", errors.New("secret output is not JSON; withheld")
	}
	if dec.More() {
		return "", errors.New("secret output is not one JSON document; withheld")
	}
	redactNode(doc, true)
	var out strings.Builder
	enc := json.NewEncoder(&out)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(doc); err != nil {
		return "", err
	}
	return out.String(), nil
}

// redactNode walks every object. top marks the document root and the items of a root List: they are
// Secrets by the command even without a kind field.
func redactNode(n any, top bool) {
	switch v := n.(type) {
	case map[string]any:
		if k, _ := v["kind"].(string); top || k == "Secret" {
			redactSecretObject(v)
		}
		for key, c := range v {
			redactNode(c, top && key == "items")
		}
	case []any:
		for _, c := range v {
			redactNode(c, top)
		}
	}
}

func redactSecretObject(o map[string]any) {
	for _, f := range []string{"data", "stringData"} {
		if m, ok := o[f].(map[string]any); ok {
			for k := range m {
				m[k] = Redacted
			}
		}
	}
	if md, ok := o["metadata"].(map[string]any); ok {
		if an, ok := md["annotations"].(map[string]any); ok {
			if _, has := an[lastApplied]; has {
				an[lastApplied] = Redacted
			}
		}
	}
}
