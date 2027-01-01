package notifysink

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/internal/desknotify"
)

// Show and Clear answer the notify.show and notify.clear host calls of a backend process, so the
// sink records what it posts in the order it posts it.
func (s *Sink) Show(_ context.Context, args json.RawMessage) (any, error) {
	var n struct {
		ID     string            `json:"id"`
		Title  string            `json:"title"`
		Body   string            `json:"body"`
		Thread string            `json:"thread"`
		Data   map[string]string `json:"data"`
	}
	if err := json.Unmarshal(args, &n); err != nil {
		return nil, err
	}
	return struct{}{}, s.Send(desknotify.Note{ID: n.ID, Title: n.Title, Body: n.Body, Thread: n.Thread, Data: n.Data})
}

func (s *Sink) Clear(_ context.Context, args json.RawMessage) (any, error) {
	var n struct {
		ID string `json:"id"`
	}
	if err := json.Unmarshal(args, &n); err != nil {
		return nil, err
	}
	return struct{}{}, s.Remove(n.ID)
}
