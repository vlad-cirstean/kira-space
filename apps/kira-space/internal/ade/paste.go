package ade

import "strings"

// Bracketed paste: a terminal treats text between these sequences as pasted, so a newline inside is
// not submit.
const (
	bracketedPasteStart = "\x1b[200~"
	bracketedPasteEnd   = "\x1b[201~"
)

// normalizeMessage maps CRLF and CR to LF and drops control chars except \n and \t, so
// \x1b[20\x1b[201~1~ cannot reassemble.
func normalizeMessage(s string) string {
	s = strings.ReplaceAll(s, "\r\n", "\n")
	s = strings.ReplaceAll(s, "\r", "\n")
	return strings.Map(func(r rune) rune {
		if r == '\n' || r == '\t' {
			return r
		}
		if r < 0x20 || r == 0x7f || (r >= 0x80 && r <= 0x9f) {
			return -1
		}
		return r
	}, s)
}

// pasteBytes renders message as a bracketed-paste write plus the submitting Enter, as two slices
// for Tracker.Send; a pause between them is unverified.
func pasteBytes(message string) (paste []byte, enter []byte) {
	normalized := normalizeMessage(message)
	paste = []byte(bracketedPasteStart + normalized + bracketedPasteEnd)
	enter = []byte("\r")
	return paste, enter
}
