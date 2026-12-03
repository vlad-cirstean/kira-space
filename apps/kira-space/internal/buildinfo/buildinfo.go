// Package buildinfo carries the build's version, stamped at link time.
package buildinfo

// Version is this app's version string, defined only here. The literal is the development value; a var, not a const, because `-X` writes
// only string variables.
var Version = "0.0.0-dev"
