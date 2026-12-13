package claude

import (
	"sync"
)

// opened collects the terminals the window seam opens for backend-started launches (agent.spawn,
// an orchestrator restart), as a window would.
type opened struct {
	mu  sync.Mutex
	ids []string
}
