// Package logging installs the process-wide slog default that internal/storage/repos and
// internal/enginehost already log through (P53/P54's late-bound seam) — a daily-rolling file
// under the app home logs folder, mirroring src/main/log.ts's electron-log configuration.
package logging

import (
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"sync"
	"time"
)

type dailyWriter struct {
	mu       sync.Mutex
	now      func() time.Time
	dir      string
	openDate string
	file     *os.File
}

func newDailyWriter(dir string, now func() time.Time) *dailyWriter {
	return &dailyWriter{dir: dir, now: now}
}

func (w *dailyWriter) Write(p []byte) (int, error) {
	w.mu.Lock()
	defer w.mu.Unlock()

	date := w.now().Format("2006-01-02")
	if date != w.openDate {
		if w.file != nil {
			_ = w.file.Close()
		}
		path := filepath.Join(w.dir, "kira-"+date+".log")
		f, err := os.OpenFile(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
		if err != nil {
			return 0, err
		}
		w.file = f
		w.openDate = date
	}
	return w.file.Write(p)
}

var level slog.LevelVar

// In a dev build (isDev) the same records also go to stderr, mirroring electron-log's console
// transport (silenced only under NODE_ENV=test, which has no Go analogue since tests here use their
// own captured logger, per helpers_test.go). dir/isDev are explicit arguments, not read from
// internal/config, because this package is repo-root internal/ and cannot import either app's
// internal/config (Go's internal/ visibility rule).
func Init(dir string, isDev bool) error {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}

	var w io.Writer = newDailyWriter(dir, time.Now)
	if isDev {
		w = io.MultiWriter(w, os.Stderr)
	}

	slog.SetDefault(slog.New(slog.NewTextHandler(w, &slog.HandlerOptions{Level: &level})))
	return nil
}

// An unrecognized value is a no-op, never a panic — it can only reach here from an
// already-validated settings write (model.ValidLogLevel).
func SetLevel(s string) {
	switch s {
	case "off":
		level.Set(slog.LevelError + 4)
	case "error":
		level.Set(slog.LevelError)
	case "warn":
		level.Set(slog.LevelWarn)
	case "info":
		level.Set(slog.LevelInfo)
	case "debug":
		level.Set(slog.LevelDebug)
	}
}
