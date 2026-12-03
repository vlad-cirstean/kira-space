// Package kiratime is the hoist of both apps' own storage/model/time.go —
// byte-identical in each, no dependencies of its own.
package kiratime

import "time"

// Every TEXT timestamp Go writes must use this format.
const jsISOFormat = "2006-01-02T15:04:05.000Z"

// NowISO returns the current time formatted exactly as JavaScript's toISOString() would.
func NowISO() string {
	return FormatISO(time.Now())
}

// FormatISO formats t as JavaScript's toISOString() would, for any TEXT timestamp not derived from "now" (e.g. a retention cutoff).
func FormatISO(t time.Time) string {
	return t.UTC().Format(jsISOFormat)
}

// ParseISO parses FormatISO and NowISO output (and the Node engine's toISOString()); it accepts RFC3339Nano too, since not
// every producer trims to three fractional digits.
func ParseISO(s string) (time.Time, error) {
	if t, err := time.Parse(jsISOFormat, s); err == nil {
		return t, nil
	}
	return time.Parse(time.RFC3339Nano, s)
}

// NowMs returns the current time as unix milliseconds, the form INTEGER instant columns store.
func NowMs() int64 { return time.Now().UnixMilli() }

// ISOToMs converts an ISO timestamp to unix milliseconds at the repo boundary.
func ISOToMs(s string) (int64, error) {
	t, err := ParseISO(s)
	if err != nil {
		return 0, err
	}
	return t.UnixMilli(), nil
}

// MsToISO is the inverse of ISOToMs: it returns the wire form of a stored instant.
func MsToISO(ms int64) string { return FormatISO(time.UnixMilli(ms)) }

// ISOOrZero is ISOToMs for a value that is always written by this code; a malformed one reads as 0.
func ISOOrZero(s string) int64 {
	ms, err := ISOToMs(s)
	if err != nil {
		return 0
	}
	return ms
}
