// Package logging installs the process-wide slog default, a daily-rolling file under the app home
// logs folder.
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
	mu  sync.Mutex
	now func() time.Time
	dir string
	// name starts each file name: <name>-<date>.log.
	name     string
	openDate string
	file     *os.File
}

func newDailyWriter(dir, name string, now func() time.Time) *dailyWriter {
	return &dailyWriter{dir: dir, name: name, now: now}
}

func (w *dailyWriter) Write(p []byte) (int, error) {
	w.mu.Lock()
	defer w.mu.Unlock()

	date := w.now().Format("2006-01-02")
	if date != w.openDate {
		if w.file != nil {
			_ = w.file.Close()
		}
		path := filepath.Join(w.dir, w.name+"-"+date+".log")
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

// appName starts the app's own log files.
const appName = "kira"

// In a dev build (isDev) records also go to stderr; dir and isDev are arguments because a repo-root
// package cannot import an app's internal/config.
func Init(dir string, isDev bool) error {
	return InitNamed(dir, appName, isDev)
}

// InitNamed is Init for a second program on one logs folder: its files are <name>-<date>.log, as
// two processes appending to one file would mix lines.
func InitNamed(dir, name string, isDev bool) error {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}

	var w io.Writer = newDailyWriter(dir, name, time.Now)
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
