// Package livework is the test copy of the wire types of apps/kira-space/internal/livework.
package livework

type Item struct {
	Host   string
	Kind   string
	Owner  string
	Runner bool
}

type Summary struct {
	Agents   int           `json:"agents"`
	Runs     int           `json:"runs"`
	Scripts  int           `json:"scripts"`
	Other    int           `json:"other"`
	Keepable int           `json:"keepable"`
	Hosts    []HostSummary `json:"hosts"`
}

type HostSummary struct {
	Host  string `json:"host"`
	Name  string `json:"name"`
	Total int    `json:"total"`
}

const LocalHost = "local"
