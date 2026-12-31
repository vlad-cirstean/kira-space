package oldhome

import (
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
)

// Difference is one way the new home is not what the old one should have become. Column is "" for
// a whole row, Key "" for a whole table or file.
type Difference struct {
	Table, Key, Column, Old, New string
	What                         string
}

func (d Difference) String() string {
	out := d.What + " " + d.Table
	if d.Key != "" {
		out += " [" + d.Key + "]"
	}
	if d.Column != "" {
		out += "." + d.Column + ": " + strconv.Quote(d.Old) + " -> " + strconv.Quote(d.New)
	}
	return out
}

// Report is what a comparison found.
type Report struct {
	// Changed counts, per step or start rule, the rows it changed, added or removed.
	Changed     map[string]int
	Differences []Difference
}

// Expect applies the steps between the versions of old and to, and returns the expected state and
// the rows each step changed.
func Expect(old *State, to map[string]int) (*State, map[string]int) {
	want := old.Clone()
	changed := map[string]int{}
	for _, step := range SQLSteps {
		from, ok := old.Versions[step.DB]
		if !ok || step.Version <= from || step.Version > to[step.DB] {
			continue
		}
		before := want.Clone()
		step.Apply(want)
		changed[step.ID] = len(diff(before, want))
	}
	want.Versions = maps.Clone(to)
	return want, changed
}

// Upgraded compares a home after an upgrade alone: no start, so no other change is allowed.
func Upgraded(old, after *State) Report {
	want, changed := Expect(old, after.Versions)
	return Report{Changed: changed, Differences: diff(want, after)}
}

// Compare compares a home after the upgraded app has started on it: the changes of any start and
// of the steps in code are allowed, each by its own narrow rule.
func Compare(old, after *State) Report {
	return started(old, after, startRules)
}

// Again compares a home with itself after one more start: nothing may change but what every start
// does.
func Again(first, second *State) Report {
	return started(first, second, slices.DeleteFunc(slices.Clone(startRules), func(r startRule) bool { return !r.every }))
}

func started(old, after *State, rules []startRule) Report {
	want, changed := Expect(old, after.Versions)
	for _, rule := range rules {
		before := want.Clone()
		rule.apply(want, after)
		if n := len(diff(before, want)); n > 0 {
			changed[rule.name] += n
		}
	}
	return Report{Changed: changed, Differences: diff(want, after)}
}

// diff lists every difference; a row counts in one table at most, so a lost and a doubled row both
// show.
func diff(want, got *State) []Difference {
	var out []Difference
	for _, name := range got.Doubled {
		out = append(out, Difference{Table: name, What: "table in two files"})
	}
	for _, db := range keys(want.Versions, got.Versions) {
		if want.Versions[db] != got.Versions[db] {
			out = append(out, Difference{Table: db, Column: "schema_version", Old: strconv.Itoa(want.Versions[db]), New: strconv.Itoa(got.Versions[db]), What: "version"})
		}
	}
	for _, name := range keys(want.Tables, got.Tables) {
		a, b := want.Tables[name], got.Tables[name]
		switch {
		case b == nil:
			out = append(out, Difference{Table: name, What: "lost table"})
			continue
		case a == nil:
			a = &Table{}
			if len(b.Rows) == 0 {
				out = append(out, Difference{Table: name, What: "unknown table"})
			}
		}
		for _, k := range keys(a.Rows, b.Rows) {
			x, y := a.Rows[k], b.Rows[k]
			switch {
			case y == nil:
				out = append(out, Difference{Table: name, Key: k, What: "lost row"})
			case x == nil:
				out = append(out, Difference{Table: name, Key: k, What: "added row"})
			default:
				for _, c := range keys(x, y) {
					xv, xok := x[c]
					yv, yok := y[c]
					if xv != yv || xok != yok {
						out = append(out, Difference{Table: name, Key: k, Column: c, Old: xv, New: yv, What: "changed"})
					}
				}
			}
		}
	}
	for _, f := range keys(want.Files, got.Files) {
		a, aok := want.Files[f]
		b, bok := got.Files[f]
		switch {
		case !bok:
			out = append(out, Difference{Table: f, What: "lost file"})
		case !aok:
			out = append(out, Difference{Table: f, What: "added file"})
		case a != b:
			out = append(out, Difference{Table: f, What: "changed file"})
		}
	}
	return out
}

func keys[V any](a, b map[string]V) []string {
	out := slices.Collect(maps.Keys(a))
	for k := range b {
		if _, ok := a[k]; !ok {
			out = append(out, k)
		}
	}
	slices.Sort(out)
	return out
}

// Lines is the differences one per line.
func (r Report) Lines() string {
	var b strings.Builder
	for _, d := range r.Differences {
		fmt.Fprintln(&b, d)
	}
	return b.String()
}

func number(s string) int64 {
	n, _ := strconv.ParseInt(s, 10, 64)
	return n
}
