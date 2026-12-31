package gitsession

// crawait.go: a pushed head has no checks until the host registers them, and that does not move
// updatedAt. Such a request reads as pending for a bounded time, so a repo with no CI is not polled
// for good.

import (
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// crAwait is one repository's requests awaiting checks, by number.
type crAwait struct {
	mu    sync.Mutex
	until map[int]time.Time
	// seen is the tracking tips last found off a request's head.
	seen map[int]string
}

func (a *crAwait) add(number int, until time.Time) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.until == nil {
		a.until = map[int]time.Time{}
	}
	a.until[number] = until
}

func (a *crAwait) done(number int) {
	a.mu.Lock()
	defer a.mu.Unlock()
	delete(a.until, number)
}

func (a *crAwait) has(number int, now time.Time) bool {
	a.mu.Lock()
	defer a.mu.Unlock()
	return now.Before(a.until[number])
}

// moved records tips and reports whether they differ from the ones recorded before.
func (a *crAwait) moved(number int, tips string) bool {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.seen == nil {
		a.seen = map[int]string{}
	}
	old := a.seen[number]
	a.seen[number] = tips
	return old != tips
}

func (s *crSyncer) awaits(number int) bool {
	s.mu.Lock()
	key := s.key
	s.mu.Unlock()
	k := s.share.find(key)
	return k != nil && k.await.has(number, time.Now())
}

// trackingTips is the remote-tracking tips of every branch name; read once per run.
func (r *crRun) trackingTips() map[string][]string {
	if r.tips != nil {
		return r.tips
	}
	r.tips = map[string][]string{}
	refs, err := r.s.e.Refs(r.ctx)
	if err != nil {
		slog.Warn("githost: tracking tips", "scope", "gitsession", "repo", r.s.e.Summary.RepoID, "err", err)
		return r.tips
	}
	for _, b := range refs.RemoteBranches {
		if _, name, ok := strings.Cut(b.ShortName, "/"); ok {
			r.tips[name] = append(r.tips[name], b.ObjectID)
		}
	}
	return r.tips
}

// offTips is the tracking tips of a branch of this repository when none is head, else nil.
func (r *crRun) offTips(headOwner, headRef, head string) []string {
	if !strings.EqualFold(headOwner, r.repo.Owner) {
		return nil
	}
	tips := r.trackingTips()[headRef]
	if slices.Contains(tips, head) {
		return nil
	}
	return tips
}

// pushed is the open requests whose branch moved off the stored head since the last look. It
// reaches a host whose listing does not show a push.
func (r *crRun) pushed(open []model.GitHostChangeRequest) map[int]bool {
	out := map[int]bool{}
	until := time.Now().Add(r.s.cfg.AwaitChecks)
	for _, row := range open {
		tips := r.offTips(row.HeadOwner, row.HeadRef, row.HeadSha)
		if len(tips) == 0 || !r.k.await.moved(row.Number, strings.Join(tips, " ")) {
			continue
		}
		r.k.await.add(row.Number, until)
		out[row.Number] = true
	}
	return out
}

// noteHeads awaits the checks of each live request whose head is new, before items are stored. The
// first ingest says nothing about a push.
func (r *crRun) noteHeads(items []githost.ChangeRequest) bool {
	if !r.st.BackfillComplete && r.st.DeltaFloor == 0 {
		return true
	}
	open, err := r.s.store.OpenChangeRequests(r.key)
	if err != nil {
		return r.storeErr(err)
	}
	heads := make(map[int]string, len(open))
	for _, row := range open {
		heads[row.Number] = row.HeadSha
	}
	until := time.Now().Add(r.s.cfg.AwaitChecks)
	for _, cr := range items {
		old, known := heads[cr.Number]
		switch {
		case cr.State != "open" && cr.State != "draft",
			cr.ChecksState != "" && len(r.offTips(cr.HeadOwner, cr.HeadRef, cr.HeadSha)) == 0:
			r.k.await.done(cr.Number)
		case !known || old != cr.HeadSha:
			r.k.await.add(cr.Number, until)
		}
	}
	return true
}
