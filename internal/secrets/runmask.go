package secrets

import (
	"errors"
	"strconv"
)

// A background run (headless script, smart script, worktree prepare script) can outlive the
// process that planned it. Its masker dies with that process, and re-resolving the values cannot
// rebuild typed per-run params or a value edited while the app was closed. So the exact values
// are sealed at launch and opened when a later process adopts the run.

// ErrMaskUnreadable: a sealed mask value no longer decrypts (the cipher key changed).
var ErrMaskUnreadable = errors.New("secrets: run mask unreadable")

// SealMask stores vals as owner's run mask, replacing any earlier one. No values writes nothing.
func SealMask(st *Store, owner string, vals []string) error {
	if len(vals) == 0 {
		return nil
	}
	if err := st.Prune(st.db, ScopeRunMask, owner, nil); err != nil {
		return err
	}
	for i, v := range vals {
		if err := st.Put(st.db, ScopeRunMask, owner, strconv.Itoa(i), v); err != nil {
			return errors.Join(err, DropMask(st, owner))
		}
	}
	return nil
}

// OpenMask rebuilds the masker sealed for owner; nil masks nothing (no values were sealed).
// ErrMaskUnreadable comes with a nil masker when any value fails to decrypt.
func OpenMask(st *Store, owner string) (*Masker, error) {
	vals, bad, err := st.Open(ScopeRunMask, owner)
	if err != nil {
		return nil, err
	}
	if len(bad) > 0 {
		return nil, ErrMaskUnreadable
	}
	list := make([]string, 0, len(vals))
	for _, v := range vals {
		list = append(list, v)
	}
	return NewMasker(list...), nil
}

// DropMask forgets owner's run mask.
func DropMask(st *Store, owner string) error { return st.Prune(st.db, ScopeRunMask, owner, nil) }

// MaskOwners lists the owners that hold a sealed run mask.
func MaskOwners(st *Store) ([]string, error) {
	names, err := st.Names(ScopeRunMask)
	if err != nil {
		return nil, err
	}
	owners := make([]string, 0, len(names))
	for o := range names {
		owners = append(owners, o)
	}
	return owners, nil
}
