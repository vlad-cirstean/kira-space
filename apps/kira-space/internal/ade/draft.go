package ade

import (
	"bytes"
	"strconv"
	"strings"
	"unicode/utf8"
)

// draft.go: whether the owner has unsent text on a terminal's input line, from the bytes their
// keystrokes send. It counts characters and keeps none of them. An edit it cannot follow (word
// delete, history recall) leaves a stale count, which only holds mail back until Enter or Ctrl-C.

const (
	keyCtrlC     = 0x03
	keyBackspace = 0x08
	keyEnter     = '\r'
	keyCtrlU     = 0x15
	keyEscape    = 0x1b
	keyDelete    = 0x7f
	// draftEscapeMax bounds an unfinished sequence kept across writes; a longer one is dropped.
	draftEscapeMax = 4096
)

type draft struct {
	count int
	// pending is an escape sequence split over writes.
	pending []byte
	// paste is set inside a bracketed paste, where Enter inserts a line.
	paste bool
	// slash is set when the last typed character was "\", which turns Enter into a new line.
	slash bool
}

func (d *draft) empty() bool { return d.count == 0 }

func (d *draft) clear() { d.count, d.slash = 0, false }

func (d *draft) typed(r rune) {
	d.count++
	d.slash = r == '\\'
}

// feed applies one write of the owner's input.
func (d *draft) feed(data []byte) {
	if len(d.pending) > 0 {
		lone := len(d.pending) == 1
		// A lone Escape at a write's end is the key itself unless the next write continues it.
		if !lone || (len(data) > 0 && bytes.IndexByte([]byte("[O]P_^"), data[0]) >= 0) {
			data = append(d.pending, data...)
		}
		d.pending = nil
	}
	for len(data) > 0 {
		if data[0] == keyEscape {
			n := d.sequence(data)
			if n == 0 {
				if len(data) <= draftEscapeMax {
					d.pending = bytes.Clone(data)
				}
				return
			}
			data = data[n:]
			continue
		}
		r, size := utf8.DecodeRune(data)
		// The tail bytes of a rune split over writes count nothing: its lead byte already did.
		if r != utf8.RuneError || size != 1 || utf8.RuneStart(data[0]) {
			d.key(r)
		}
		data = data[size:]
	}
}

// key applies one typed byte or rune.
func (d *draft) key(r rune) {
	if d.paste {
		if r >= 0x20 || r == '\n' || r == '\r' || r == '\t' {
			d.typed(r)
		}
		return
	}
	switch {
	case r == keyEnter:
		if d.slash {
			d.slash = false
			return
		}
		d.clear()
	case r == keyCtrlC || r == keyCtrlU:
		d.clear()
	case r == keyBackspace || r == keyDelete:
		d.count = max(d.count-1, 0)
		d.slash = false
	case r == '\n' || r >= 0x20: // Ctrl-J inserts a line
		d.typed(r)
	}
}

// sequence consumes the escape sequence at the start of data and returns its length, 0 when unfinished.
// Focus and mouse reports, query replies and arrow keys change nothing.
func (d *draft) sequence(data []byte) int {
	if len(data) < 2 {
		return 0
	}
	switch data[1] {
	case '[':
		return d.csi(data)
	case 'O': // SS3: function and arrow keys
		if len(data) < 3 {
			return 0
		}
		return 3
	case ']', 'P', '_', '^': // a string reply, ended by BEL or ESC \
		for i := 2; i < len(data); i++ {
			if data[i] == 0x07 {
				return i + 1
			}
			if data[i] == keyEscape && i+1 < len(data) && data[i+1] == '\\' {
				return i + 2
			}
		}
		return 0
	case keyEscape:
		return 1
	}
	// Alt with a key: Alt+Enter inserts a line, the rest edit or move.
	_, size := utf8.DecodeRune(data[1:])
	return 1 + size
}

func (d *draft) csi(data []byte) int {
	end := 2
	for end < len(data) && (data[end] < 0x40 || data[end] > 0x7e) {
		end++
	}
	if end >= len(data) {
		return 0
	}
	params, final := string(data[2:end]), data[end]
	n := end + 1
	switch {
	case final == 'M' && params == "": // X10 mouse: three bytes follow
		if len(data) < n+3 {
			return 0
		}
		return n + 3
	case final == '~' && params == "200":
		d.paste = true
	case final == '~' && params == "201":
		d.paste = false
	case final == 'u':
		code, mods, _ := strings.Cut(params, ";")
		d.extendedKey(code, mods)
	case final == '~' && strings.HasPrefix(params, "27;"): // modifyOtherKeys
		if parts := strings.Split(params, ";"); len(parts) == 3 {
			d.extendedKey(parts[2], parts[1])
		}
	}
	return n
}

// extendedKey applies a key a terminal reports as a code and modifiers (1 is none, 5 is Ctrl).
func (d *draft) extendedKey(code, mods string) {
	c, err := strconv.Atoi(code)
	if err != nil {
		return // a query reply
	}
	mod, _, _ := strings.Cut(mods, ":")
	switch mod {
	case "", "1":
		if c == keyEnter || c == keyBackspace || c == keyDelete || (c >= 0x20 && c < 0xE000) {
			d.key(rune(c))
		}
	case "2": // shift: a capital or a symbol, or a new line
		if c == keyEnter {
			d.typed('\n')
		} else if c >= 0x20 && c < 0xE000 && c != keyDelete {
			d.typed(rune(c))
		}
	case "5":
		if c == 'c' || c == 'u' {
			d.clear()
		}
	}
}
