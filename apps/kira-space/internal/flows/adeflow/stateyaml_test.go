package adeflow_test

// stateChildren is the chain.children list of a parsed state.yaml.
func stateChildren(doc map[string]any) []map[string]any {
	chain, _ := doc["chain"].(map[string]any)
	list, _ := chain["children"].([]any)
	out := make([]map[string]any, 0, len(list))
	for _, c := range list {
		if m, ok := c.(map[string]any); ok {
			out = append(out, m)
		}
	}
	return out
}
