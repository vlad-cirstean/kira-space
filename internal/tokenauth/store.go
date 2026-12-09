package tokenauth

// Kinds of persisted grant: one MCP server each.
const (
	KindAgent = "agent"
	KindDB    = "db"
)

// Persisted is one grant of an agent that outlives the desktop process: the salted hash of its
// token and the grant the server rebuilds from. The raw token never reaches the store.
type Persisted struct {
	Session string
	Kind    string
	Hash    []byte
	Salt    []byte
	Grant   []byte // the server's own JSON of what the token may do
}

// Store keeps Persisted grants across restarts.
type Store interface {
	// Put adds a grant, or replaces the one with the same session, kind and hash.
	Put(Persisted) error
	// Delete drops the grant of that session, kind and hash.
	Delete(session, kind string, hash []byte) error
	// List returns the session's grants of one kind.
	List(session, kind string) ([]Persisted, error)
	// Prune drops every grant whose session is not in keep.
	Prune(keep []string) error
}
