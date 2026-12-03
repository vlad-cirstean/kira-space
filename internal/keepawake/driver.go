package keepawake

import (
	"log/slog"
	"runtime"
)

// Driver is one OS's keep-awake assertion — acquire/release, exactly the pair SPEC names.
type Driver interface {
	Acquire() error
	Release()
	Supported() bool
}

// NewPlatformDriver selects the darwin driver on macOS and a documented no-op everywhere else
// (SPEC: "every other OS stays a documented no-op") — NewPlatformLocator's own shape
// (internal/gitclient/discovery.go).
func NewPlatformDriver() Driver {
	if runtime.GOOS == "darwin" {
		return newCaffeinateDriver()
	}
	return noopDriver{platform: runtime.GOOS}
}

type noopDriver struct{ platform string }

func (d noopDriver) Acquire() error {
	slog.Debug("keepawake: no-op driver, acquire is a no-op", "scope", "keepawake", "platform", d.platform)
	return nil
}

func (noopDriver) Release()        {}
func (noopDriver) Supported() bool { return false }
