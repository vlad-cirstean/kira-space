// Package prepared holds SQL, curl and script text an agent prepared for the user to run. The
// router carries metadata only; the window takes the content once. Nothing here runs the text.
package prepared

import (
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/ids"
)

type Kind string

const (
	KindSQL    Kind = "sql"
	KindCurl   Kind = "curl"
	KindScript Kind = "script"
)

// promptKind is the core's prompt kind of a prepared item.
const promptKind = "prepared"

const (
	maxPending      = 16
	maxPendingBytes = 4 << 20
)

// Item is one prepared piece of text; ConnectionID and Path are for sql only.
type Item struct {
	Kind         Kind   `json:"kind"`
	Text         string `json:"text"`
	ConnectionID string `json:"connectionId"`
	Path         string `json:"path"`
}

// ErrFull means too many items wait for a window.
type ErrFull struct{ Count int }

func (e ErrFull) Error() string {
	return fmt.Sprintf("%d prepared items are waiting for a Kira window; ask the user to open one", e.Count)
}

// Store is safe for concurrent use.
type Store struct {
	sink out.Prompts

	mu    sync.Mutex
	items map[string]Item
	bytes int
}

func New(sink out.Prompts) *Store {
	return &Store{sink: sink, items: map[string]Item{}}
}

// Put stores the item and opens its prompt; title is what a desktop notification shows.
func (s *Store) Put(it Item, title string) (string, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.items) >= maxPending || s.bytes+len(it.Text) > maxPendingBytes {
		return "", ErrFull{Count: len(s.items)}
	}
	id := ids.NewID()
	s.items[id] = it
	s.bytes += len(it.Text)
	if s.sink != nil {
		// Under mu so a fast Take cannot Close before this Open.
		s.sink.Open(door.PromptOpen{Kind: promptKind, Ref: id, Title: title, CreatedAt: time.Now().UnixMilli()})
	}
	return id, nil
}

// Take removes the item and closes its prompt; a second Take reports false.
func (s *Store) Take(id string) (Item, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	it, ok := s.items[id]
	if !ok {
		return Item{}, false
	}
	delete(s.items, id)
	s.bytes -= len(it.Text)
	if s.sink != nil {
		s.sink.Close(door.PromptRef{Kind: promptKind, Ref: id})
	}
	return it, true
}
