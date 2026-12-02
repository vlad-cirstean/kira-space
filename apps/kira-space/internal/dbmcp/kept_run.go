package dbmcp

import (
	"bytes"
	"math"
	"slices"
	"sync"
	"time"

	"encoding/json"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// keptRun stages the values of one call's keep filters (exec, run_query). Values reach the store only after
// the result is final.
type keptRun struct {
	store KeptStore
	scope string

	mu          sync.Mutex
	staged      map[string]json.RawMessage
	order       []string
	userDropped []string // staged values the user removed; commit reports them
	// secretNames are the staged names stored as secrets.
	secretNames map[string]bool
	secretForms []string
}

func newKeptRun(store KeptStore, scope string) *keptRun {
	return &keptRun{store: store, scope: scope, staged: map[string]json.RawMessage{}, secretNames: map[string]bool{}}
}

// stage records one value; secret values are also masked from the agent's result.
func (k *keptRun) stage(name string, value json.RawMessage, secret bool) {
	k.mu.Lock()
	defer k.mu.Unlock()
	if _, seen := k.staged[name]; !seen {
		k.order = append(k.order, name)
	}
	k.staged[name] = bytes.Clone(value)
	if secret {
		k.secretNames[name] = true
		typ, _, _, _ := keptvars.Describe(value)
		k.secretForms = append(k.secretForms, keptvars.SecretTexts(keptvars.Entry{Meta: keptvars.Meta{Type: typ}, Value: value})...)
	} else {
		delete(k.secretNames, name)
	}
}

// drop forgets the staged values: the user withheld the response, or nothing completed.
func (k *keptRun) drop() {
	if k == nil {
		return
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	for _, v := range k.staged {
		clear(v)
	}
	clear(k.staged)
	clear(k.secretNames)
	k.order = nil
}

// dropName forgets one staged write or delete the user chose not to apply. false for an unknown name.
func (k *keptRun) dropName(name string) bool {
	if k == nil {
		return false
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	v, ok := k.staged[name]
	if !ok {
		return false
	}
	clear(v)
	delete(k.staged, name)
	delete(k.secretNames, name)
	k.order = slices.DeleteFunc(k.order, func(n string) bool { return n == name })
	k.userDropped = append(k.userDropped, name)
	return true
}

// stagedViews is what the review card shows under "Will set": a preview per value, none for a secret.
func (k *keptRun) stagedViews() []HeldKeep {
	if k == nil {
		return nil
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	out := make([]HeldKeep, 0, len(k.order))
	for _, name := range k.order {
		v := k.staged[name]
		typ, items, size, _ := keptvars.Describe(v)
		h := HeldKeep{Name: name, Type: typ, Items: items, Bytes: size, Secret: k.secretNames[name]}
		if !h.Secret {
			h.Preview, h.PreviewTruncated = keptvars.Preview(v, keptvars.PreviewBytes)
		}
		out = append(out, h)
	}
	return out
}

// stagedSecret is the text of a staged secret value, for the user's reveal while its result is held. false
// for an unknown name, a value that is not secret (its preview is shown) or one already stored or dropped.
func (k *keptRun) stagedSecret(name string) (string, bool) {
	if k == nil {
		return "", false
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	v, ok := k.staged[name]
	if !ok || !k.secretNames[name] {
		return "", false
	}
	typ, _, _, _ := keptvars.Describe(v)
	return keptvars.SecretText(keptvars.Entry{Meta: keptvars.Meta{Type: typ}, Value: v}), true
}

// keptSummary is what the agent learns about a value it set: never the value.
type keptSummary struct {
	Name             string `json:"name"`
	Type             string `json:"type"`
	Items            int    `json:"items"`
	Secret           bool   `json:"secret"`
	ExpiresInSeconds int    `json:"expiresInSeconds"`
}

// errUserDropped is the refusal text for a staged value the user removed before sending the result.
const errUserDropped = "the user chose not to set it"

// keptFailure is a staged value the store refused.
type keptFailure struct {
	Name  string `json:"name"`
	Error string `json:"error"`
}

// commit stores the staged values. A refusal names its cap or rule, never a value. secretOrigin is the origin a
// secret value is bound to ("" binds none): the one its request went to, so the agent cannot send a session
// token somewhere else.
func (k *keptRun) commit(src keptvars.Source, secretOrigin string) (saved []keptSummary, failed []keptFailure) {
	if k == nil {
		return nil, nil
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	for _, name := range k.userDropped {
		failed = append(failed, keptFailure{Name: name, Error: errUserDropped})
	}
	k.userDropped = nil
	for _, name := range k.order {
		put := keptvars.Put{Scope: k.scope, Name: name, Value: k.staged[name], Secret: k.secretNames[name], Source: src}
		if k.secretNames[name] {
			put.Origin = secretOrigin
		}
		m, err := k.store.Put(put)
		if err != nil {
			failed = append(failed, keptFailure{Name: name, Error: err.Error()})
			continue
		}
		saved = append(saved, keptSummary{Name: name, Type: m.Type, Items: m.Items, Secret: m.Secret, ExpiresInSeconds: max(int(math.Ceil(time.Until(m.ExpiresAt).Seconds())), 0)})
	}
	for _, v := range k.staged {
		clear(v)
	}
	clear(k.staged)
	clear(k.secretNames)
	k.order = nil
	return saved, failed
}

// mask removes the secret values the filters kept from text bound for the agent.
func (k *keptRun) mask(text string) string {
	if k == nil {
		return text
	}
	k.mu.Lock()
	forms := slices.Clone(k.secretForms)
	k.mu.Unlock()
	if len(forms) == 0 {
		return text
	}
	return secrets.NewMasker(forms...).Mask(text)
}
