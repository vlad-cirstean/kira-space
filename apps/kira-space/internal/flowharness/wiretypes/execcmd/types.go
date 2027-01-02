package execcmd

type ReviewClasses struct {
	Read        bool `json:"read"`
	Write       bool `json:"write"`
	Destructive bool `json:"destructive"`
}
