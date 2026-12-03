package ade

import "strings"

// Bracketed paste: a terminal in bracketed-paste mode treats everything between these two sequences
// as pasted text rather than typed keystrokes — the TUI's own line-editing never interprets a
// newline inside the message as "submit".
const (
	bracketedPasteStart = "\x1b[200~"
	bracketedPasteEnd   = "\x1b[201~"
)

// normalizeMessage prepares text for the initial CLI prompt or a forwarded paste: CRLF and bare CR become
// LF (no stray \r in the pty write) and other control chars (ESC, C1, DEL) are dropped, keeping \n and \t.
// Dropping ESC defeats a nested \x1b[20\x1b[201~1~ that a single-pass replace would reassemble into
// end-of-paste.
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

// pasteBytes renders message as a bracketed-paste write plus the submitting Enter, as two slices so
// Tracker.Send writes them separately: whether Claude Code's TUI needs a pause between them is unverified,
// and this lets a delay be added without restructuring.
func pasteBytes(message string) (paste []byte, enter []byte) {
	normalized := normalizeMessage(message)
	paste = []byte(bracketedPasteStart + normalized + bracketedPasteEnd)
	enter = []byte("\r")
	return paste, enter
}
