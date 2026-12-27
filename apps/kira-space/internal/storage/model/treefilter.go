package model

// TreeVisibility is a set of hidden node kinds and hidden paths, not a rule list.
type TreeVisibility struct {
	HiddenKinds []string `json:"hiddenKinds"`
	HiddenPaths []string `json:"hiddenPaths"`
}

// EmptyVisibility hides nothing.
func EmptyVisibility() TreeVisibility {
	return TreeVisibility{HiddenKinds: []string{}, HiddenPaths: []string{}}
}
