package rig

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Browser records OpenURL calls.
type Browser struct {
	mu   sync.Mutex
	URLs []string
	Err  error
}

func (b *Browser) OpenURL(url string) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.URLs = append(b.URLs, url)
	return b.Err
}

func (b *Browser) Opened() []string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return append([]string(nil), b.URLs...)
}

type FileOpener struct {
	mu       sync.Mutex
	opened   []string
	revealed []string
}

func (f *FileOpener) OpenFile(path string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.opened = append(f.opened, path)
	return nil
}

func (f *FileOpener) RevealFile(path string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.revealed = append(f.revealed, path)
	return nil
}

func (f *FileOpener) OpenedFiles() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.opened...)
}

func (f *FileOpener) RevealedFiles() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.revealed...)
}

type ClipImage struct {
	Name string
	Data []byte
}

// ImageClipboard records multi-image writes; multi is off by default.
type ImageClipboard struct {
	mu     sync.Mutex
	multi  bool
	fail   error
	writes [][]ClipImage
}

// SetMulti turns multi-image support on or off.
func (c *ImageClipboard) SetMulti(v bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.multi = v
}

func (c *ImageClipboard) SetFail(err error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.fail = err
}

func (c *ImageClipboard) MultiImage() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.multi
}

// WriteImages reads each file now, as the real clipboard does.
func (c *ImageClipboard) WriteImages(paths []string) error {
	batch := make([]ClipImage, 0, len(paths))
	for _, p := range paths {
		data, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		batch = append(batch, ClipImage{Name: filepath.Base(p), Data: data})
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.fail != nil {
		return c.fail
	}
	c.writes = append(c.writes, batch)
	return nil
}

func (c *ImageClipboard) Writes() [][]ClipImage {
	c.mu.Lock()
	defer c.mu.Unlock()
	return append([][]ClipImage(nil), c.writes...)
}

// Dialogs answers the native pickers from queues; an empty queue answers like a cancel.
type Dialogs struct {
	mu          sync.Mutex
	directories []string
	files       [][]string
	single      []string
	saves       []string
	// Every call is recorded, in order.
	Directory []hostcall.OpenDirectoryArgs
	Files     []hostcall.OpenFileArgs
	File      []hostcall.OpenFileArgs
	Save      []hostcall.SaveFileArgs
}

func (d *Dialogs) AnswerSave(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.saves = append(d.saves, path)
}

func (d *Dialogs) AnswerFile(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.single = append(d.single, path)
}

func (d *Dialogs) AnswerDirectory(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.directories = append(d.directories, path)
}

func (d *Dialogs) AnswerFiles(paths ...string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.files = append(d.files, paths)
}

func next[T any](queue *[]T) (first T) {
	if len(*queue) > 0 {
		first, *queue = (*queue)[0], (*queue)[1:]
	}
	return first
}

func (d *Dialogs) SaveFile(req hostcall.SaveFileArgs) string {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Save = append(d.Save, req)
	return next(&d.saves)
}

func (d *Dialogs) OpenFile(req hostcall.OpenFileArgs) string {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.File = append(d.File, req)
	return next(&d.single)
}

func (d *Dialogs) OpenDirectory(req hostcall.OpenDirectoryArgs) string {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Directory = append(d.Directory, req)
	return next(&d.directories)
}

func (d *Dialogs) OpenFiles(req hostcall.OpenFileArgs) []string {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Files = append(d.Files, req)
	return next(&d.files)
}

type KeepAwakeDriver struct {
	mu       sync.Mutex
	held     bool
	Acquires int
	Releases int
	// OnRelease runs inside Release. A test blocks it to hold a quit part-way through teardown.
	OnRelease func()
}

func (k *KeepAwakeDriver) Acquire() error {
	k.mu.Lock()
	defer k.mu.Unlock()
	k.held = true
	k.Acquires++
	return nil
}

func (k *KeepAwakeDriver) Release() {
	k.mu.Lock()
	k.held = false
	k.Releases++
	hook := k.OnRelease
	k.mu.Unlock()
	if hook != nil {
		hook()
	}
}

func (k *KeepAwakeDriver) Supported() bool { return true }

func (k *KeepAwakeDriver) Held() bool {
	k.mu.Lock()
	defer k.mu.Unlock()
	return k.held
}

// WindowFocus records window raises in order and keeps the focus state a raise sets.
type WindowFocus struct {
	mu      sync.Mutex
	keys    []string
	focused map[string]bool
}

func (w *WindowFocus) Focused(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.focused[key]
}

func (w *WindowFocus) Focus(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.focused == nil {
		w.focused = map[string]bool{}
	}
	w.keys = append(w.keys, key)
	w.focused[key] = true
	return true
}

func (w *WindowFocus) Blur() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.focused = nil
}

func (w *WindowFocus) Keys() []string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return append([]string(nil), w.keys...)
}

// Clipboard fakes the system clipboard text.
type Clipboard struct {
	mu    sync.Mutex
	text  string
	has   bool
	reads int
}

// SetText puts text on the clipboard.
func (c *Clipboard) SetText(s string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.text, c.has = s, true
}

// SetEmpty leaves nothing (or non-text content) on the clipboard.
func (c *Clipboard) SetEmpty() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.text, c.has = "", false
}

// Text is the app's read; it counts reads.
func (c *Clipboard) Text() (string, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.reads++
	return c.text, c.has
}

// Reads is how many times the app read the clipboard.
func (c *Clipboard) Reads() int {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.reads
}

type Shortcuts struct {
	mu        sync.Mutex
	callbacks map[string]func()
	failNext  error
	registers int
}

// Reset forgets every registration, as a relaunched process starts with none.
func (s *Shortcuts) Reset() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.callbacks, s.failNext, s.registers = map[string]func(){}, nil, 0
}

func (s *Shortcuts) Register(accel string, cb func()) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.registers++
	if err := s.failNext; err != nil {
		s.failNext = nil
		return err
	}
	if _, ok := s.callbacks[accel]; ok {
		return fmt.Errorf("global shortcut %q is already registered", accel)
	}
	if s.callbacks == nil {
		s.callbacks = map[string]func(){}
	}
	s.callbacks[accel] = cb
	return nil
}

func (s *Shortcuts) Unregister(accel string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.callbacks[accel]; !ok {
		return fmt.Errorf("global shortcut %q is not registered", accel)
	}
	delete(s.callbacks, accel)
	return nil
}

// FailNext makes the next Register return err.
func (s *Shortcuts) FailNext(err error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.failNext = err
}

// Registered lists the registered accelerators, sorted.
func (s *Shortcuts) Registered() []string {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([]string, 0, len(s.callbacks))
	for a := range s.callbacks {
		out = append(out, a)
	}
	slices.Sort(out)
	return out
}

// Registers is how many Register calls the app made, failed ones included.
func (s *Shortcuts) Registers() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.registers
}

func (s *Shortcuts) Fire(t testing.TB, accel string) {
	t.Helper()
	s.mu.Lock()
	cb := s.callbacks[accel]
	s.mu.Unlock()
	if cb == nil {
		t.Fatalf("Fire(%q): not registered (have %v)", accel, s.Registered())
	}
	cb()
}
