package bridge

import "github.com/kirathecat/kira-studio/internal/docker"

// DockerService is the binding-name shim over docker.BoundService, like TerminalService.
type DockerService struct {
	*docker.BoundService
}
