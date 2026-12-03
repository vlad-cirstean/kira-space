package bridge

import "github.com/kirathecat/kira-studio/internal/docker"

// DockerService is the binding-name shim over internal/docker.BoundService, like TerminalService.
type DockerService struct {
	*docker.BoundService
}
