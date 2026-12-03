// Package buildinfo carries the build's version, stamped at link time.
package buildinfo

// Version is this app's version string, and the single place it is defined. The literal here is the
// *development* value. It is deliberately a var, not a const: `-X` can only write to a string
// variable.
var Version = "0.0.0-dev"
