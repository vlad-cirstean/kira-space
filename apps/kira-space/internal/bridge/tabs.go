package bridge

import (
	"sort"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appstorage"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// TabsService persists a window's tabs in the `tabs` table and moves them between windows.
type TabsService struct {
	Deps appcore.Deps
	// Windows is set by BindShell; zero means no shell.
	Windows TabWindows
	// Terminals re-owns a Runs terminal's session; zero refuses terminal moves.
	Terminals TabTerminals

	inbox tabInbox
}

type TabWindows struct {
	Geometry func() []shell.WindowGeom
	// Open opens a window from an already-persisted record; nil Bounds cascades.
	Open  func(rec shell.WindowRecord)
	Focus func(key string) bool
	Close func(key string) bool
	// Positions reports whether window positions are global (false on Wayland).
	Positions func() bool
}

type TabTerminals struct {
	Reown func(id, from, to string) bool
}

type tabInbox struct {
	mu      sync.Mutex
	entries map[string][]TabInbound
}

func (b *tabInbox) push(key string, in TabInbound) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.entries == nil {
		b.entries = map[string][]TabInbound{}
	}
	b.entries[key] = append(b.entries[key], in)
}

func (b *tabInbox) pop(key string) []TabInbound {
	b.mu.Lock()
	defer b.mu.Unlock()
	out := b.entries[key]
	delete(b.entries, key)
	if out == nil {
		out = []TabInbound{}
	}
	return out
}

// ForgetTabWindow drops key's inbox when its window closes unpulled; a function, so it stays
// unbound.
func ForgetTabWindow(s *TabsService, key string) {
	s.inbox.mu.Lock()
	delete(s.inbox.entries, key)
	s.inbox.mu.Unlock()
}

type TabsListArgs struct {
	WindowKey string `json:"windowKey"`
}

func (s *TabsService) List(args TabsListArgs) ([]model.TabRecord, error) {
	if args.WindowKey == "" {
		return nil, ipcerr.Required("windowKey")
	}
	return appstorage.ListWindowTabs(s.Deps.Repos.Windows, s.Deps.Repos.Tabs, args.WindowKey)
}

type TabsSaveArgs struct {
	WindowKey string            `json:"windowKey"`
	Tabs      []model.TabRecord `json:"tabs"`
}

func (s *TabsService) Save(args TabsSaveArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	return appstorage.SaveWindowTabs(s.Deps.Repos.Windows, s.Deps.Repos.Tabs, args.WindowKey, args.Tabs)
}

// TabDrop is a drag-out pointerup in the source window's client CSS px.
type TabDrop struct {
	ClientX     float64 `json:"clientX"`
	ClientY     float64 `json:"clientY"`
	GrabX       float64 `json:"grabX"`
	GrabY       float64 `json:"grabY"`
	InnerWidth  float64 `json:"innerWidth"`
	InnerHeight float64 `json:"innerHeight"`
}

// TabTerminal travels untouched with a moved Runs terminal tab.
type TabTerminal struct {
	Snapshot string `json:"snapshot"` // SerializeAddon output, at most 4 MiB
	Cols     int    `json:"cols"`
	Rows     int    `json:"rows"`
	Status   string `json:"status"` // running | exited | failed
	ExitCode *int   `json:"exitCode,omitempty"`
	Error    string `json:"error,omitempty"`
	Shell    string `json:"shell"`
}

const (
	maxMoveTabs          = 100
	maxMoveSnapshotBytes = 16 << 20
)

// TabsMoveArgs moves tabs out of WindowKey; exactly one of Target, NewWindow, Drop.
type TabsMoveArgs struct {
	WindowKey string       `json:"windowKey"`
	Tabs      []TabInbound `json:"tabs"` // source strip order
	Target    string       `json:"target"`
	NewWindow bool         `json:"newWindow"`
	Drop      *TabDrop     `json:"drop"`
}

type TabsMoveResult struct {
	WindowKey string `json:"windowKey"`
	Created   bool   `json:"created"`
}

type TabInbound struct {
	Tab       model.TabRecord `json:"tab"`
	Incognito bool            `json:"incognito"`
	Terminal  *TabTerminal    `json:"terminal,omitempty"`
	// Focus marks the entry the target activates; Go sets it.
	Focus bool `json:"focus"`
}

// TabWindowTarget is another live window; Number is 1-based by stored order among live real
// windows.
type TabWindowTarget struct {
	Key    string `json:"key"`
	Number int    `json:"number"`
}

type TabCaps struct {
	DragOut bool `json:"dragOut"`
}

func realWindows(geo []shell.WindowGeom) []shell.WindowGeom {
	out := make([]shell.WindowGeom, 0, len(geo))
	for _, g := range geo {
		if !g.Ephemeral {
			out = append(out, g)
		}
	}
	sort.Slice(out, func(i, j int) bool {
		if out[i].Order != out[j].Order {
			return out[i].Order < out[j].Order
		}
		return out[i].Key < out[j].Key
	})
	return out
}

func hasWindow(geo []shell.WindowGeom, key string) bool {
	for _, g := range geo {
		if g.Key == key {
			return true
		}
	}
	return false
}

func (s *TabsService) validateMove(args TabsMoveArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	dests := 0
	if args.Target != "" {
		dests++
	}
	if args.NewWindow {
		dests++
	}
	if args.Drop != nil {
		dests++
	}
	if dests != 1 {
		return ipcerr.Contract("exactly one of target, newWindow, drop is required")
	}
	if args.Target == args.WindowKey {
		return ipcerr.Contract("target window is the source window")
	}
	if len(args.Tabs) == 0 || len(args.Tabs) > maxMoveTabs {
		return ipcerr.Contract("tabs: 1 to %d tabs per move", maxMoveTabs)
	}
	seen := make(map[string]bool, len(args.Tabs))
	snapshots := 0
	for _, e := range args.Tabs {
		t := e.Tab
		if err := t.Validate(); err != nil {
			return ipcerr.Contract("%s", err.Error())
		}
		if seen[t.ID] {
			return ipcerr.Contract("tab %s is repeated", t.ID)
		}
		seen[t.ID] = true
		if !model.IsMovableTab(t) {
			return ipcerr.Contract("tab %s: kind %q cannot move between windows", t.ID, t.Kind)
		}
		if e.Terminal != nil && t.Kind != "terminal" {
			return ipcerr.Contract("tab %s: terminal payload on a %s tab", t.ID, t.Kind)
		}
		if t.Kind == "terminal" && s.Terminals.Reown == nil {
			return ipcerr.Contract("this build cannot move terminals")
		}
		if e.Terminal != nil {
			snapshots += len(e.Terminal.Snapshot)
		}
	}
	if snapshots > maxMoveSnapshotBytes {
		return ipcerr.Contract("terminal snapshots total over %d bytes", maxMoveSnapshotBytes)
	}
	if s.Windows.Geometry == nil || s.Windows.Open == nil {
		return ipcerr.Contract("this build cannot open a window")
	}
	return nil
}

// Move re-keys tabs to a named window, a new one or the drag-out drop in one transaction; the
// target pulls them through Inbound.
func (s *TabsService) Move(args TabsMoveArgs) (TabsMoveResult, error) {
	if err := s.validateMove(args); err != nil {
		return TabsMoveResult{}, err
	}
	geo := s.Windows.Geometry()
	src := args.WindowKey
	if !hasWindow(geo, src) || !windowReal(geo, src) {
		return TabsMoveResult{}, ipcerr.Contract("unknown window: %s", src)
	}
	dst, newWindow, bounds, err := s.destination(args, geo)
	if err != nil {
		return TabsMoveResult{}, err
	}
	if dst == src {
		return TabsMoveResult{WindowKey: src}, nil
	}

	var created *shell.WindowRecord
	if newWindow {
		rec, err := s.createWindow(bounds)
		if err != nil {
			return TabsMoveResult{}, err
		}
		created, dst = rec, rec.Key
	}
	moves := make([]appstorage.TabMove[model.TabRecord], len(args.Tabs))
	for i, e := range args.Tabs {
		moves[i] = appstorage.TabMove[model.TabRecord]{Rec: e.Tab, Persist: !e.Incognito && !model.IsSessionTabKind(e.Tab.Kind)}
	}
	if err := appstorage.MoveWindowTabs(s.Deps.Repos.Windows, s.Deps.Repos.Tabs, src, dst, moves); err != nil {
		if created != nil {
			_ = s.Deps.Repos.Windows.Delete(created.Key)
		}
		return TabsMoveResult{}, err
	}
	focus := 0
	for i, e := range args.Tabs {
		if e.Tab.Active {
			focus = i
			break
		}
	}
	for i, e := range args.Tabs {
		if e.Tab.Kind == "terminal" {
			// false: the session already ended; the snapshot and held exit carry it.
			s.Terminals.Reown(e.Tab.ID, src, dst)
		}
		e.Focus = i == focus
		s.inbox.push(dst, e)
	}
	if created != nil {
		s.Windows.Open(*created)
	} else {
		s.Deps.Events.EmitTo(dst, ChannelTabsInbound, nil)
		if s.Windows.Focus != nil {
			s.Windows.Focus(dst)
		}
	}
	return TabsMoveResult{WindowKey: dst, Created: created != nil}, nil
}

func windowReal(geo []shell.WindowGeom, key string) bool {
	for _, g := range geo {
		if g.Key == key {
			return !g.Ephemeral
		}
	}
	return false
}

// destination resolves a window key or newWindow bounds (nil = cascade).
func (s *TabsService) destination(args TabsMoveArgs, geo []shell.WindowGeom) (key string, newWindow bool, bounds *shell.WindowBounds, err error) {
	src := args.WindowKey
	switch {
	case args.Target != "":
		if !windowReal(geo, args.Target) {
			return "", false, nil, ipcerr.Contract("unknown window: %s", args.Target)
		}
		return args.Target, false, nil, nil
	case args.NewWindow:
		return "", true, nil, nil
	}
	if s.Windows.Positions == nil || !s.Windows.Positions() {
		return "", false, nil, ipcerr.Contract("window positions are unavailable here: drag-out is off")
	}
	var srcBounds shell.WindowBounds
	for _, g := range geo {
		if g.Key == src {
			srcBounds = g.Bounds
		}
	}
	d := args.Drop
	in := shell.DropInput{ClientX: d.ClientX, ClientY: d.ClientY, GrabX: d.GrabX, GrabY: d.GrabY, InnerWidth: d.InnerWidth, InnerHeight: d.InnerHeight}
	x, y := shell.DropPoint(srcBounds, in)
	key, inSource, ok := shell.DropTarget(geo, src, x, y)
	switch {
	case inSource:
		return src, false, nil, nil
	case ok:
		return key, false, nil, nil
	}
	torn := shell.TornBounds(srcBounds, in)
	return "", true, &torn, nil
}

func (s *TabsService) createWindow(bounds *shell.WindowBounds) (*shell.WindowRecord, error) {
	records, err := s.Deps.Repos.Windows.List()
	if err != nil {
		return nil, ipcerr.Internal(err.Error())
	}
	order := 0
	for _, r := range records {
		if r.Order >= order {
			order = r.Order + 1
		}
	}
	rec := shell.WindowRecord{Key: ids.NewID(), Order: order, Bounds: bounds}
	if err := s.Deps.Repos.Windows.Create(rec); err != nil {
		return nil, ipcerr.Internal(err.Error())
	}
	return &rec, nil
}

func (s *TabsService) Inbound(args TabsListArgs) ([]TabInbound, error) {
	if args.WindowKey == "" {
		return nil, ipcerr.Required("windowKey")
	}
	return s.inbox.pop(args.WindowKey), nil
}

// Targets lists the other live real windows, numbered from 1 by stored order.
func (s *TabsService) Targets(args TabsListArgs) ([]TabWindowTarget, error) {
	if args.WindowKey == "" {
		return nil, ipcerr.Required("windowKey")
	}
	out := []TabWindowTarget{}
	if s.Windows.Geometry == nil {
		return out, nil
	}
	for i, g := range realWindows(s.Windows.Geometry()) {
		if g.Key != args.WindowKey {
			out = append(out, TabWindowTarget{Key: g.Key, Number: i + 1})
		}
	}
	return out, nil
}

func (s *TabsService) Capabilities() TabCaps {
	return TabCaps{DragOut: s.Windows.Geometry != nil && s.Windows.Open != nil && s.Windows.Positions != nil && s.Windows.Positions()}
}

// CloseEmptyWindow closes this window when it holds no tab and another real window is live.
func (s *TabsService) CloseEmptyWindow(args TabsListArgs) (bool, error) {
	if args.WindowKey == "" {
		return false, ipcerr.Required("windowKey")
	}
	if s.Windows.Geometry == nil || s.Windows.Close == nil {
		return false, nil
	}
	real := realWindows(s.Windows.Geometry())
	if !windowReal(real, args.WindowKey) || len(real) < 2 {
		return false, nil
	}
	tabs, err := appstorage.ListWindowTabs(s.Deps.Repos.Windows, s.Deps.Repos.Tabs, args.WindowKey)
	if err != nil {
		return false, err
	}
	if len(tabs) > 0 {
		return false, nil
	}
	return s.Windows.Close(args.WindowKey), nil
}
