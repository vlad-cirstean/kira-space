package dbmcp

import (
	"encoding/json"
	"fmt"
	"sync"

	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

func (p *SessionPool) persist(id SessionIdentity, hash, salt []byte) error {
	doc, err := json.Marshal(id)
	if err != nil {
		return err
	}
	return p.Store.Put(tokenauth.Persisted{Session: id.SessionID, Kind: tokenauth.KindDB, Hash: hash, Salt: salt, Grant: doc})
}

// Restore registers the stored grants of session again with the hashes they were minted with, so
// the tokens an agent holds keep working, and starts the server so the runner's proxy finds it.
// The one release drops them and their rows.
func (p *SessionPool) Restore(session string) (func(), error) {
	if p.Store == nil {
		return func() {}, nil
	}
	rows, err := p.Store.List(session, tokenauth.KindDB)
	if err != nil {
		return nil, err
	}
	if len(rows) == 0 {
		return func() {}, nil
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if err := p.startLocked(); err != nil {
		return nil, err
	}
	// Decode first so a bad row leaves nothing registered.
	ids := make([]SessionIdentity, len(rows))
	for i, row := range rows {
		if err := json.Unmarshal(row.Grant, &ids[i]); err != nil {
			return nil, fmt.Errorf("dbmcp: restore grant of %s: %w", session, err)
		}
	}
	var releases []func()
	for i, row := range rows {
		id := ids[i]
		tokenID := p.tokens.add(row.Hash, row.Salt, id)
		p.grants++
		var once sync.Once
		hash := row.Hash
		releases = append(releases, func() { once.Do(func() { p.release(tokenID, id, hash) }) })
	}
	return func() {
		for _, r := range releases {
			r()
		}
	}, nil
}

// Port is the session server's loopback port, 0 when it is not running.
func (p *SessionPool) Port() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.srv == nil {
		return 0
	}
	return p.srv.Port()
}
