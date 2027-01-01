package block

import "example/mixed"

// The core's type is never named here.
func read() string {
	h := mixed.New()
	return h.Repo.Get() + h.Repo.Name
}

var _ = read
