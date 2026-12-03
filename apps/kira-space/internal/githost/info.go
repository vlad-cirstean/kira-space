package githost

// Terms is a provider's display text.
type Terms struct {
	Label              string `json:"label"`
	ChangeRequest      string `json:"changeRequest"`
	ChangeRequestNoun  string `json:"changeRequestNoun"`
	ChangeRequestShort string `json:"changeRequestShort"`
	CLI                string `json:"cli"`
}

// Info is what the UI needs to name one provider.
type Info struct {
	ID string `json:"id"`
	Terms
}

// Describe projects p onto Info.
func Describe(p Provider) Info {
	return Info{ID: p.ID(), Terms: p.Terms()}
}

// Providers is the wire result of listing every registered provider.
type Providers struct {
	Providers []Info `json:"providers"`
}
