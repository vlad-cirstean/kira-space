package proto

// MCP proxy message type ids (block 96-99).
const (
	TypeMCPEnv      uint = 96
	TypeMCPEnvReply uint = 97
	TypeMCPDial     uint = 98
	TypeMCPReady    uint = 99
)

// The MCP servers the daemon proxies to the desktop.
const (
	MCPAgent = "agent" // Kira's agent tools: finish_step, Space, git, review
	MCPDB    = "db"    // the database and exec tools of a session
	// MCPScript is the tools of a smart script run (scriptruns). Added after MCPAgent and MCPDB.
	MCPScript = "script"
)

// MCPEnv asks where agents reach the daemon's MCP proxy.
type MCPEnv struct {
	Head
	Req uint `cbor:"id"`
}

// MCPEnvReply holds the loopback ports of the proxy listeners (127.0.0.1). They are stored
// beside the daemon's state and reused on restart, so an MCP config written into the host stays
// valid across desktop and daemon restarts. Script is 0 from a daemon that has no script listener.
type MCPEnvReply struct {
	Head
	Req    uint `cbor:"id"`
	Agent  int  `cbor:"agent"`
	DB     int  `cbor:"db"`
	Script int  `cbor:"script,omitempty"`
}

// MCPDial is sent by the daemon on a new stream to the desktop link, one per connection an agent
// opens to a proxy listener. The desktop answers MCPReady or Error; after MCPReady the stream
// carries the raw HTTP bytes both ways, with half-close.
type MCPDial struct {
	Head
	Which string `cbor:"which"`
}

// MCPReady accepts an MCPDial.
type MCPReady struct {
	Head
}
