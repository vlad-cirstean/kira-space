package execcmd

import (
	"encoding/json"
	"errors"
	"strings"
)

// Redacted replaces every secret value kubectl printed.
const Redacted = "<redacted>"

const lastApplied = "kubectl.kubernetes.io/last-applied-configuration"

// RedactSecrets blanks Secret values (data, stringData, last-applied annotation) in kubectl JSON;
// non-JSON is an error.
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

// redactNode walks every object; top marks the root and a root List's items, Secrets by command
// even with no kind.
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
