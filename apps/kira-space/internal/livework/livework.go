// Package livework merges the work a quit or a Stop all would end: what kira-runner daemons hold
// (listed over their links) and what runs inside this process (local agent terminals, runs,
// scripts). One item per (kind, owner), whichever source reports it.
package livework

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
)

// LocalHost is the host id of this computer.
const LocalHost = "local"

const (
	// listBudget bounds one runner listing; a link that does not answer is skipped.
	listBudget = 2 * time.Second
	// stopGrace is how long a runner hangs sessions up before it kills them.
	stopGrace = 3 * time.Second
)

// ErrHostOffline is what a stop returns for a host whose link is down: asking would wait for a
// reconnect that may never come.
var ErrHostOffline = errors.New("host is offline")

// Item is one piece of live work. Runner items are held by a kira-runner; others run in this
// process.
type Item struct {
	Host, Kind, Owner string
	Runner            bool
}

// Link is the client of one running daemon.
type Link struct {
	Host, Name string
	Client     *client.Client
}

// Runners is a source of runner-held work: this computer's runner, later Docker hosts.
type Runners interface {
	// Held is what this desktop knows it started, from memory: safe on the main thread.
	Held() []Item
	// Links are the daemons that run now; none is started.
	Links(ctx context.Context) []Link
	// Keeps reports whether a quit in keep mode leaves item running.
	Keeps(Item) bool
}

// Local is one kind of in-process work.
type Local struct {
	Kind    string
	IDs     func() []string // from memory
	StopAll func(ctx context.Context) error
	// Stop ends the named owners, each as a stop by the user. Nil: this kind never runs in a host.
	Stop func(ctx context.Context, owners []string) error
}

// Service answers what is live and stops it.
type Service struct {
	local []Local

	mu      sync.Mutex
	runners []Runners

	quitStops atomic.Bool
}

// New builds a Service over the in-process sources.
func New(local ...Local) *Service { return &Service{local: local} }

// AddRunners adds a runner source.
func (s *Service) AddRunners(r Runners) {
	s.mu.Lock()
	s.runners = append(s.runners, r)
	s.mu.Unlock()
}

func (s *Service) sources() []Runners {
	s.mu.Lock()
	defer s.mu.Unlock()
	return append([]Runners(nil), s.runners...)
}

func (s *Service) localItems() []Item {
	var out []Item
	for _, l := range s.local {
		for _, id := range l.IDs() {
			out = append(out, Item{Host: LocalHost, Kind: l.Kind, Owner: id})
		}
	}
	return out
}

// Known is the work this desktop knows from memory, with no request to a runner: the quit gate
// runs on the main thread and must not block.
func (s *Service) Known() Summary {
	runners := s.sources()
	var items []Item
	for _, r := range runners {
		items = append(items, r.Held()...)
	}
	return merge(append(items, s.localItems()...), runners, nil)
}

// Live is Known plus each running daemon's own listing, so sessions this desktop does not hold
// (an older daemon's, untagged) show as other. host "" is every host.
func (s *Service) Live(ctx context.Context, host string) (Summary, error) {
	runners := s.sources()
	var items []Item
	names := map[string]string{}
	for _, r := range runners {
		items = append(items, r.Held()...)
	}
	for _, l := range s.links(ctx, runners) {
		names[l.Host] = l.Name
		if host != "" && l.Host != host {
			continue
		}
		items = append(items, s.listing(ctx, l)...)
	}
	items = append(items, s.localItems()...)
	if host != "" {
		items = filterHost(items, host)
	}
	return merge(items, runners, names), nil
}

func filterHost(items []Item, host string) []Item {
	out := items[:0]
	for _, it := range items {
		if it.Host == host {
			out = append(out, it)
		}
	}
	return out
}

func (s *Service) links(ctx context.Context, runners []Runners) []Link {
	out := make([]Link, 0, len(runners))
	for _, r := range runners {
		out = append(out, r.Links(ctx)...)
	}
	return out
}

// reachable reports whether the link is up; a request to any other state waits for a reconnect.
func reachable(l Link) bool {
	st, _ := l.Client.State()
	return st == client.StateConnected
}

// listing is the running sessions of one daemon as items; a daemon that does not answer in time
// yields none.
func (s *Service) listing(ctx context.Context, l Link) []Item {
	if !reachable(l) {
		return nil
	}
	ctx, cancel := context.WithTimeout(ctx, listBudget)
	defer cancel()
	live, err := l.Client.Live(ctx)
	if err != nil {
		slog.Warn("live work: runner listing skipped", "scope", "lifecycle", "host", l.Host, "err", err)
		return nil
	}
	out := make([]Item, 0, len(live))
	for _, si := range live {
		owner := si.Tag.Owner
		if owner == "" {
			owner = si.Session
		}
		out = append(out, Item{Host: l.Host, Kind: si.Tag.Kind, Owner: owner, Runner: true})
	}
	return out
}

// StopAll ends the work of host ("" is every host): local work through its own services first,
// each recording a stop by the user, then every runner session of the host as the backstop.
func (s *Service) StopAll(ctx context.Context, host string) error {
	links := s.links(ctx, s.sources())
	if host != "" && host != LocalHost {
		// Its owners would wait on a link that is down: refuse the whole stop.
		for _, l := range links {
			if l.Host == host && !reachable(l) {
				return fmt.Errorf("%s: %w", hostName(l), ErrHostOffline)
			}
		}
	}
	var errs []error
	if host == "" || host == LocalHost {
		errs = append(errs, s.stopLocal(ctx))
	} else {
		errs = append(errs, s.stopHosted(ctx, host))
	}
	for _, l := range links {
		if host != "" && l.Host != host {
			continue
		}
		if !reachable(l) {
			errs = append(errs, fmt.Errorf("%s: %w", hostName(l), ErrHostOffline))
			continue
		}
		if _, err := l.Client.StopAll(ctx, stopGrace, false); err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", hostName(l), err))
		}
	}
	return errors.Join(errs...)
}

func hostName(l Link) string {
	if l.Name != "" {
		return l.Name
	}
	return l.Host
}

// stopHosted ends the work of one host through the in-process owners that track it, so each ends
// as a stop by the user and not as the exit the runner's own stop would show.
func (s *Service) stopHosted(ctx context.Context, host string) error {
	runners := s.sources()
	var items []Item
	for _, r := range runners {
		items = append(items, r.Held()...)
	}
	for _, l := range s.links(ctx, runners) {
		if l.Host == host {
			items = append(items, s.listing(ctx, l)...)
		}
	}
	owners := map[string][]string{}
	for _, it := range filterHost(items, host) {
		if !slices.Contains(owners[it.Kind], it.Owner) {
			owners[it.Kind] = append(owners[it.Kind], it.Owner)
		}
	}
	errs := make([]error, len(s.local))
	var wg sync.WaitGroup
	for i, l := range s.local {
		if l.Stop == nil || len(owners[l.Kind]) == 0 {
			continue
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			errs[i] = l.Stop(ctx, owners[l.Kind])
		}()
	}
	wg.Wait()
	return errors.Join(errs...)
}

func (s *Service) stopLocal(ctx context.Context) error {
	errs := make([]error, len(s.local))
	var wg sync.WaitGroup
	for i, l := range s.local {
		wg.Add(1)
		go func() {
			defer wg.Done()
			errs[i] = l.StopAll(ctx)
		}()
	}
	wg.Wait()
	return errors.Join(errs...)
}

// SetQuitStops makes the quit in progress stop all work instead of leaving it running.
func (s *Service) SetQuitStops(stop bool) { s.quitStops.Store(stop) }

// QuitStops reports the choice SetQuitStops made.
func (s *Service) QuitStops() bool { return s.quitStops.Load() }

// StopRunners ends every session on every running daemon and closes the daemons: the last step
// of a quit that stops all work. Daemons are stopped concurrently and bounded by ctx.
func (s *Service) StopRunners(ctx context.Context) {
	var wg sync.WaitGroup
	for _, l := range s.links(ctx, s.sources()) {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if _, err := l.Client.StopAll(ctx, stopGrace, true); err != nil {
				slog.Warn("live work: stop runner", "scope", "lifecycle", "host", l.Host, "err", err)
			}
		}()
	}
	wg.Wait()
}
