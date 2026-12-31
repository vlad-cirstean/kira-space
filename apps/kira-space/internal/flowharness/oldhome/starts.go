package oldhome

// startRule is a change the app makes on a start, upgrade or not, or a step in code. Each states
// the rows it may touch as narrowly as the app's own condition; after is the state found.
type startRule struct {
	name  string
	apply func(want, after *State)
}

var startRules = []startRule{}
