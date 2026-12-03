// Package gitcred holds git credential prompts until a Kira Space window answers; ADE board prompts
// carry no origin window.
package gitcred

import (
	"context"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/notify"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Prompt is one pending prompt as a window renders it; never logged, as it can carry a just-typed
// username.
type Prompt struct {
	RequestID string `json:"requestId"`
	// Source is the asking connection's client label.
	Source    string `json:"source"`
	RepoLabel string `json:"repoLabel"`
	Prompt    string `json:"prompt"`
	Masked    bool   `json:"masked"`
	// Origin is the window key the git op came from, "" for a background op.
	Origin string `json:"origin"`
}

// Snapshot is every pending prompt, oldest first.
type Snapshot = []Prompt

type entry struct {
	prompt Prompt
	answer chan string // buffered 1; at most one send or close over the entry's lifetime.
}

// Relay is a FIFO of pending prompts fanned out as ordered snapshots.
type Relay struct {
	// Prompts routes each prompt to a window and an OS notification; nil routes none.
	Prompts prompts.Sink

	mu      sync.Mutex
	queue   *notify.PendingQueue[*entry]
	emitter notify.OrderedEmitter[Snapshot]
}

func New() *Relay {
	return &Relay{queue: notify.NewPendingQueue[*entry]()}
}

func (r *Relay) Subscribe(fn func(Snapshot)) (unsubscribe func()) {
	return r.emitter.Subscribe(fn)
}

func (r *Relay) Pending() Snapshot {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.snapshotLocked()
}

func (r *Relay) snapshotLocked() Snapshot {
	items := r.queue.Snapshot()
	out := make(Snapshot, 0, len(items))
	for _, e := range items {
		out = append(out, e.prompt)
	}
	return out
}

func (r *Relay) Ask(ctx context.Context, source string, req gitaskpass.Request) (string, bool) {
	return r.AskFrom(ctx, "", source, req)
}

// AskFrom enqueues req, publishes it and blocks until a window answers or ctx ends; every
// unanswered outcome returns ("", false).
func (r *Relay) AskFrom(ctx context.Context, origin, source string, req gitaskpass.Request) (string, bool) {
	e := &entry{
		prompt: Prompt{
			RequestID: ids.NewID(), Source: source, RepoLabel: req.RepoLabel,
			Prompt: req.Prompt, Masked: req.Masked, Origin: origin,
		},
		answer: make(chan string, 1),
	}
	id := e.prompt.RequestID

	r.mu.Lock()
	r.queue.Add(id, e)
	r.openPromptLocked(e.prompt)
	seq, snap := r.emitter.NextSeq(), r.snapshotLocked()
	r.mu.Unlock()
	r.emitter.Emit(seq, snap)

	select {
	case secret, ok := <-e.answer:
		if !ok || secret == "" {
			return "", false
		}
		return secret, true
	case <-ctx.Done():
		r.withdraw(id)
		return "", false
	}
}

func (r *Relay) withdraw(id string) {
	r.mu.Lock()
	_, ok := r.queue.Remove(id)
	r.closePromptLocked(id)
	seq, snap := r.emitter.NextSeq(), r.snapshotLocked()
	r.mu.Unlock()
	if ok {
		r.emitter.Emit(seq, snap)
	}
}

// Provide answers requestID (nil dismisses); the entry leaves the queue first, so a second answer
// or unknown id reports false, never an error.
func (r *Relay) Provide(requestID string, secret *string) bool {
	r.mu.Lock()
	e, ok := r.queue.Remove(requestID)
	r.closePromptLocked(requestID)
	seq, snap := r.emitter.NextSeq(), r.snapshotLocked()
	r.mu.Unlock()
	if !ok {
		return false
	}
	r.emitter.Emit(seq, snap)
	if secret == nil {
		close(e.answer)
	} else {
		e.answer <- *secret
	}
	return true
}

// openPromptLocked registers the prompt with the router; the title carries the repository only,
// never the prompt text.
func (r *Relay) openPromptLocked(p Prompt) {
	if r.Prompts == nil {
		return
	}
	title := i18n.T("backend.prompt.gitCredential.title", nil)
	if p.RepoLabel != "" {
		title = i18n.T("backend.prompt.gitCredentialNamed.title", map[string]string{"repository": p.RepoLabel})
	}
	r.Prompts.Open(prompts.Prompt{
		ID: prompts.ID(prompts.KindGitCredential, p.RequestID), Kind: prompts.KindGitCredential,
		Ref: p.RequestID, Origin: p.Origin, Title: title,
	})
}

func (r *Relay) closePromptLocked(requestID string) {
	if r.Prompts != nil {
		r.Prompts.Close(prompts.ID(prompts.KindGitCredential, requestID))
	}
}
