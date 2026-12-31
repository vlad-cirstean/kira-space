// Package testseam is the wire contract between a test build of the backend and the test process
// that drives it: HostCalls the backend asks the test, and Calls the test asks the backend. It
// holds names and message types, no behaviour. Nothing in the product imports it.
//
// Durations and times are whole milliseconds (suffix Ms; a time counts from the Unix epoch). A
// row with hostcall.Empty as Args or Result carries none.
package testseam
