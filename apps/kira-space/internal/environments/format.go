// Package environments keeps the app's environments as config files in <home>/config/environments;
// the files are the source of truth, the environments tables a projection only this package writes,
// and secret values stay out. It also owns {{name}} substitution, the gated reveal and the one
// precedence of environment over collection variables.
package environments

// File is one environment file.
type File struct {
	Name        string     `json:"name"`
	Description string     `json:"description,omitempty"`
	Color       string     `json:"color,omitempty"`
	Variables   []Variable `json:"variables,omitempty"`
	// AgentAutoApproveReads skips approval for body-less GET, HEAD and OPTIONS agent requests.
	AgentAutoApproveReads bool `json:"agentAutoApproveReads,omitempty"`
	// AgentReview overrides the app setting holding agent responses for review.
	AgentReview *AgentReview `json:"agentReview,omitempty"`
}

// AgentReview is the review per request class: inherit, review or send; unset is inherit.
type AgentReview struct {
	Read  string `json:"read,omitempty"`
	Write string `json:"write,omitempty"`
}

// Variable holds a plain Value or a Secret reference (`${secret:name}`), never both.
type Variable struct {
	Name        string `json:"name"`
	Value       string `json:"value,omitempty"`
	Secret      string `json:"secret,omitempty"`
	Description string `json:"description,omitempty"`
	// Agent makes the variable agent-usable; AgentHosts bounds where a secret may be sent.
	Agent      bool     `json:"agent,omitempty"`
	AgentHosts []string `json:"agentHosts,omitempty"`
}

// OrDefault is v, or def when v is empty.
func OrDefault(v, def string) string {
	if v == "" {
		return def
	}
	return v
}
