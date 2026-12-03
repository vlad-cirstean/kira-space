package configsync

// side is one version of a unit; ok is false when the unit is absent.
type side struct {
	val string
	ok  bool
}

func (a side) equal(b side) bool { return a.ok == b.ok && a.val == b.val }

// verdict is what a three-way decision does to a unit.
type verdict int

const (
	// verdictNone leaves the local unit.
	verdictNone verdict = iota
	// verdictTake writes the shared version, or removes the unit if shared lacks it.
	verdictTake
	// verdictConflict needs the user's choice; default keeps local.
	verdictConflict
)

// decide is the three-way rule: ours is local, base the last applied shared version, theirs what a
// pull applies; unsynced units have no base.
func decide(ours, base, theirs side) verdict {
	switch {
	case theirs.equal(base):
		return verdictNone
	case ours.equal(base):
		return verdictTake
	case ours.equal(theirs):
		return verdictNone
	}
	return verdictConflict
}

// effective is theirs after per-unit deactivation: a deactivated unit is absent.
func effective(theirs side, deactivated bool) side {
	if deactivated {
		return side{}
	}
	return theirs
}
