package gitstore

// Interner assigns each distinct string a stable insertion-order uint32 id.
type Interner struct {
	ids    map[string]uint32
	values []string
}

func NewInterner() *Interner {
	return &Interner{ids: make(map[string]uint32)}
}

// Intern returns s's id, minting the next id the first time s is seen.
func (in *Interner) Intern(s string) uint32 {
	if id, ok := in.ids[s]; ok {
		return id
	}
	id := uint32(len(in.values))
	in.ids[s] = id
	in.values = append(in.values, s)
	return id
}

// Size is the number of distinct strings interned so far.
func (in *Interner) Size() int { return len(in.values) }

// ValuesFrom returns the dictionary delta: strings interned since base (inclusive), never the whole dictionary.
func (in *Interner) ValuesFrom(base int) []string {
	if base < 0 {
		base = 0
	}
	if base >= len(in.values) {
		return nil
	}
	return in.values[base:]
}
