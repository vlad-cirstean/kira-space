package wireapp

import "sync"

// covered holds each test seam method the package's backends asked or were asked.
var covered sync.Map

// Covered reports whether method, of testseam's Calls or HostCalls, has crossed the wire.
func Covered(method string) bool {
	_, ok := covered.Load(method)
	return ok
}
