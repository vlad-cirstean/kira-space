// Package filehandlers reads and changes which app opens Kira Space's file types; LaunchServices is
// the source of truth, the only stored state is the previous handler.
package filehandlers

import (
	"errors"
	"fmt"
	"path/filepath"
	"sort"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filetypes"
)

type App struct {
	Path     string `json:"path"`
	BundleID string `json:"bundleId"`
	Name     string `json:"name"`
}

var ErrUnsupported = errors.New("default apps can be changed only in the installed macOS app")

type Registry interface {
	Supported() bool
	// Resolve maps ext to its content type; dynamic means the system declares none.
	Resolve(ext string) (uti string, dynamic bool)
	Default(uti string) (App, error)
	SetDefault(uti, appPath string) error
	Self() App
}

type Unsupported struct{}

func (Unsupported) Supported() bool                 { return false }
func (Unsupported) Resolve(string) (string, bool)   { return "", true }
func (Unsupported) Default(string) (App, error)     { return App{}, ErrUnsupported }
func (Unsupported) SetDefault(string, string) error { return ErrUnsupported }
func (Unsupported) Self() App                       { return App{} }

const (
	StateSelf        = "self"
	StateOther       = "other"
	StateNone        = "none"
	StateUnavailable = "unavailable"
)

type ExtStatus struct {
	Ext     string `json:"ext"`
	UTI     string `json:"uti"`
	State   string `json:"state"`
	Handler *App   `json:"handler"`
}

type Group struct {
	ID         string      `json:"id"`
	Extensions []ExtStatus `json:"extensions"`
}

type StatusResult struct {
	Supported bool    `json:"supported"`
	Groups    []Group `json:"groups"`
}

type SetArgs struct {
	Exts []string `json:"exts"`
	On   bool     `json:"on"`
}

type SetResult struct {
	Unrestored []string `json:"unrestored"`
}

type PreviousStore interface {
	Get(ext string) (appPath string, ok bool, err error)
	Put(ext, appPath, bundleID string) error
	Delete(ext string) error
}

type Service struct {
	Registry Registry
	Previous PreviousStore
}

func isSelf(self, app App) bool {
	if app.Path == "" {
		return false
	}
	if self.BundleID != "" && app.BundleID == self.BundleID {
		return true
	}
	return self.Path != "" && filepath.Clean(app.Path) == filepath.Clean(self.Path)
}

func (s *Service) Status() (StatusResult, error) {
	out := StatusResult{Supported: s.Registry.Supported(), Groups: []Group{}}
	if !out.Supported {
		return out, nil
	}
	self := s.Registry.Self()
	for _, g := range filetypes.Groups {
		group := Group{ID: g.ID, Extensions: []ExtStatus{}}
		for _, e := range filetypes.ByGroup(g.ID) {
			row := ExtStatus{Ext: e.Ext, State: StateUnavailable}
			uti, dynamic := s.Registry.Resolve(e.Ext)
			row.UTI = uti
			if !dynamic {
				app, err := s.Registry.Default(uti)
				switch {
				case err != nil || app.Path == "":
					row.State = StateNone
				case isSelf(self, app):
					row.State, row.Handler = StateSelf, &app
				default:
					row.State, row.Handler = StateOther, &app
				}
			}
			group.Extensions = append(group.Extensions, row)
		}
		out.Groups = append(out.Groups, group)
	}
	return out, nil
}

// Set makes Kira Space (on) or the saved app (off) the default; an extension that cannot be
// restored stays on Kira Space, in Unrestored.
func (s *Service) Set(args SetArgs) (SetResult, error) {
	res := SetResult{Unrestored: []string{}}
	if !s.Registry.Supported() {
		return res, ErrUnsupported
	}
	for _, ext := range args.Exts {
		if _, ok := filetypes.Lookup(ext); !ok {
			return res, fmt.Errorf("unknown file extension %q", ext)
		}
	}
	self := s.Registry.Self()
	idx := s.utiIndex()
	if args.On {
		return res, s.turnOn(self, idx, args.Exts)
	}
	for _, ext := range args.Exts {
		restored, err := s.turnOff(self, idx, ext)
		if err != nil {
			return res, err
		}
		if !restored {
			res.Unrestored = append(res.Unrestored, ext)
		}
	}
	return res, nil
}

// utiIndex resolves the vocabulary once per call, leaving out dynamic extensions.
func (s *Service) utiIndex() map[string]string {
	idx := map[string]string{}
	for _, e := range filetypes.All() {
		if uti, dynamic := s.Registry.Resolve(e.Ext); !dynamic {
			idx[e.Ext] = uti
		}
	}
	return idx
}

// sharing returns every extension resolving to uti, ext included: LaunchServices keys the default
// by type, so one saved row restores all.
func sharing(idx map[string]string, ext, uti string) []string {
	out := []string{ext}
	for e, u := range idx {
		if e != ext && u == uti {
			out = append(out, e)
		}
	}
	sort.Strings(out[1:])
	return out
}

func (s *Service) turnOn(self App, idx map[string]string, exts []string) error {
	// Read every handler before the first write: extensions sharing a type would otherwise see Kira
	// Space as handler and skip saving the replaced app.
	type target struct {
		ext, uti string
		current  App
	}
	var targets []target
	for _, ext := range exts {
		uti, ok := idx[ext]
		if !ok {
			continue
		}
		cur, err := s.Registry.Default(uti)
		if err != nil {
			cur = App{}
		}
		if !isSelf(self, cur) {
			targets = append(targets, target{ext: ext, uti: uti, current: cur})
		}
	}
	// A non-Kira handler is the app being replaced, so clear every saved row for the type first, or
	// a sibling's row wins on restore.
	for _, t := range targets {
		if err := s.deleteRows(sharing(idx, t.ext, t.uti)); err != nil {
			return err
		}
	}
	for _, t := range targets {
		if t.current.Path != "" {
			if err := s.Previous.Put(t.ext, t.current.Path, t.current.BundleID); err != nil {
				return err
			}
		}
		if err := s.Registry.SetDefault(t.uti, self.Path); err != nil {
			return fmt.Errorf("set default for .%s: %w", t.ext, err)
		}
	}
	return nil
}

// turnOff reports whether ext is off Kira Space afterwards, restoring from its row or a
// type-sharing extension's.
func (s *Service) turnOff(self App, idx map[string]string, ext string) (bool, error) {
	uti, ok := idx[ext]
	if !ok {
		return true, nil
	}
	cur, _ := s.Registry.Default(uti)
	var (
		prevPath string
		saved    []string
	)
	for _, e := range sharing(idx, ext, uti) {
		p, ok, err := s.Previous.Get(e)
		if err != nil {
			return false, err
		}
		if ok {
			if prevPath == "" {
				prevPath = p
			}
			saved = append(saved, e)
		}
	}
	if !isSelf(self, cur) {
		// A Finder change already moved it; the saved rows are stale.
		return true, s.deleteRows(saved)
	}
	if len(saved) == 0 {
		return false, nil
	}
	if err := s.Registry.SetDefault(uti, prevPath); err != nil {
		return false, nil
	}
	return true, s.deleteRows(saved)
}

func (s *Service) deleteRows(exts []string) error {
	for _, e := range exts {
		if err := s.Previous.Delete(e); err != nil {
			return err
		}
	}
	return nil
}
