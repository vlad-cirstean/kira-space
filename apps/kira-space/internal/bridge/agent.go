package bridge

import "github.com/kirathecat/kira-studio/internal/harness/agentsvc"

// AgentService is the binding-name shim over agentsvc.Service.
type AgentService struct {
	*agentsvc.Service
}
