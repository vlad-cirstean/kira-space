package apifiles

// Changes lists what a load or a write made stale in the renderer's caches.
type Changes struct {
	Tree bool
	// Config is set when a file's problem set changed.
	Config   bool
	Requests map[string]struct{}
	// Variables holds the collection ids whose variables changed.
	Variables map[string]struct{}
}

// Empty reports whether nothing changed.
func (c Changes) Empty() bool {
	return !c.Tree && !c.Config && len(c.Requests) == 0 && len(c.Variables) == 0
}

func (c *Changes) request(id string) {
	if c.Requests == nil {
		c.Requests = map[string]struct{}{}
	}
	c.Requests[id] = struct{}{}
}

func (c *Changes) variables(id string) {
	if c.Variables == nil {
		c.Variables = map[string]struct{}{}
	}
	c.Variables[id] = struct{}{}
}

func (c *Changes) merge(o Changes) {
	c.Tree = c.Tree || o.Tree
	c.Config = c.Config || o.Config
	for id := range o.Requests {
		c.request(id)
	}
	for id := range o.Variables {
		c.variables(id)
	}
}
