// Package metrics is the test copy of the wire types of internal/metrics.
package metrics

type Sample struct {
	CPUPercent   float64 `json:"cpuPercent"`
	MemoryBytes  uint64  `json:"memoryBytes"`
	LogicalCPUs  int     `json:"logicalCPUs"`
	ProcessCount int     `json:"processCount"`
	App          Usage   `json:"app"`
	Agents       Usage   `json:"agents"`
	Scripts      Usage   `json:"scripts"`
}

type Usage struct {
	CPUPercent   float64 `json:"cpuPercent"`
	MemoryBytes  uint64  `json:"memoryBytes"`
	ProcessCount int     `json:"processCount"`
}

const RescanEvery = 1
