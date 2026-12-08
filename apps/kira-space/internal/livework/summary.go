package livework

import (
	"slices"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Summary counts live work by kind. Keepable is what a quit can leave running (Keep running).
type Summary struct {
	Agents   int           `json:"agents"`
	Runs     int           `json:"runs"`
	Scripts  int           `json:"scripts"`
	Other    int           `json:"other"`
	Keepable int           `json:"keepable"`
	Hosts    []HostSummary `json:"hosts"`
}

// HostSummary is the work on one host: "local" is this computer.
type HostSummary struct {
	Host  string `json:"host"`
	Name  string `json:"name"`
	Total int    `json:"total"`
}

// Total is every counted item.
func (s Summary) Total() int { return s.Agents + s.Runs + s.Scripts + s.Other }

// key identifies one piece of work across sources: the runner's listing and the desktop's own
// knowledge describe the same agent, run or script with the same kind and owner.
type key struct{ kind, owner string }

// merge counts items, one per (kind, owner), keeping the first one seen (runner items come
// first, so they win and carry Runner).
func merge(items []Item, runners []Runners, names map[string]string) Summary {
	s := Summary{Hosts: []HostSummary{}}
	seen := map[key]bool{}
	perHost := map[string]int{}
	for _, it := range items {
		k := key{it.Kind, it.Owner}
		if seen[k] {
			continue
		}
		seen[k] = true
		switch it.Kind {
		case proto.TagAgent:
			s.Agents++
		case proto.TagRun:
			s.Runs++
		case proto.TagScript:
			s.Scripts++
		default:
			s.Other++
		}
		perHost[it.Host]++
		if it.Runner && keeps(runners, it) {
			s.Keepable++
		}
	}
	for host, n := range perHost {
		s.Hosts = append(s.Hosts, HostSummary{Host: host, Name: names[host], Total: n})
	}
	slices.SortFunc(s.Hosts, func(a, b HostSummary) int { return compareHost(a.Host, b.Host) })
	return s
}

// compareHost orders the local host first, then by id.
func compareHost(a, b string) int {
	switch {
	case a == b:
		return 0
	case a == LocalHost:
		return -1
	case b == LocalHost:
		return 1
	case a < b:
		return -1
	}
	return 1
}

func keeps(runners []Runners, it Item) bool {
	for _, r := range runners {
		if r.Keeps(it) {
			return true
		}
	}
	return false
}
