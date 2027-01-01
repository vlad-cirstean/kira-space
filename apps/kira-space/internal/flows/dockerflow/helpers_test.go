package dockerflow

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/moby/moby/api/types/container"
)

const wait = 20 * time.Second

// boot returns a booted app and a client to the real engine; skips, or fails under
// KIRA_FLOW_DOCKER=require, without one.
func boot(t *testing.T) (*wireapp.App, *rig.Docker) {
	t.Helper()
	d := rig.RequireDocker(t)
	return wireapp.New(t), d
}

// writeContext adds a docker CLI context to the home, as `docker context create` does.
func writeContext(t *testing.T, home, name, host string) {
	t.Helper()
	dir := filepath.Join(home, ".docker", "contexts", "meta", sha256Hex(name))
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	meta := fmt.Sprintf(`{"Name":%q,"Metadata":{"Description":"flow"},"Endpoints":{"docker":{"Host":%q,"SkipTLSVerify":false}}}`, name, host)
	if err := os.WriteFile(filepath.Join(dir, "meta.json"), []byte(meta), 0o644); err != nil {
		t.Fatal(err)
	}
}

// sleeper starts a labelled container that prints "ready" and sleeps; stops within a second.
func sleeper(d *rig.Docker, name string, labels map[string]string) string {
	return shellBox(d, name, "echo ready; exec sleep 300", labels)
}

func shellBox(d *rig.Docker, name, script string, labels map[string]string) string {
	return shellBoxWith(d, name, script, nil, labels)
}

// shellBoxWith runs script in a labelled container with host config; stops within a second.
func shellBoxWith(d *rig.Docker, name, script string, host *container.HostConfig, labels map[string]string) string {
	stop := 1
	return d.RunWith(name, container.Config{Cmd: []string{"sh", "-c", script}, StopTimeout: &stop}, host, labels)
}

func findContainer(list []docker.Container, id string) *docker.Container {
	for i := range list {
		if list[i].ID == id {
			return &list[i]
		}
	}
	return nil
}

// logsOf returns the lines and end state of one logs stream recorded since mark.
func logsOf(t *testing.T, app *wireapp.App, mark int, window, streamID string) (lines []docker.LogLine, ended bool, errMsg string) {
	for _, ev := range app.Events.Since(mark, docker.ChannelLogs) {
		var le docker.LogsEvent
		ev.Decode(t, &le)
		if le.StreamID != streamID || ev.Window != window {
			continue
		}
		lines = append(lines, le.Lines...)
		if le.Ended {
			ended, errMsg = true, le.Error
		}
	}
	return lines, ended, errMsg
}

func waitLines(t *testing.T, app *wireapp.App, mark int, window, streamID string, n int) []docker.LogLine {
	t.Helper()
	var lines []docker.LogLine
	testx.WaitUntil(t, wait, func() bool {
		var ended bool
		lines, ended, _ = logsOf(t, app, mark, window, streamID)
		return len(lines) >= n || ended
	})
	return lines
}

func waitLogsEnded(t *testing.T, app *wireapp.App, mark int, window, streamID string) []docker.LogLine {
	t.Helper()
	var lines []docker.LogLine
	testx.WaitUntil(t, wait, func() bool {
		var ended bool
		lines, ended, _ = logsOf(t, app, mark, window, streamID)
		return ended
	})
	return lines
}

// execOut returns the decoded output and exit of one exec session recorded since mark.
func execOut(t *testing.T, app *wireapp.App, mark int, window, id string) (out string, exited bool, code int) {
	return app.TerminalOutput(t, mark, docker.ChannelExec, window, id)
}

func write(t *testing.T, app *wireapp.App, id, text string) {
	t.Helper()
	if err := app.W.Docker.ExecWrite(docker.ExecWriteArgs{TerminalID: id, Data: base64.StdEncoding.EncodeToString([]byte(text))}); err != nil {
		t.Fatal(err)
	}
}

func statsFor(t *testing.T, app *wireapp.App, mark int, window, id string) []docker.StatsSample {
	var out []docker.StatsSample
	for _, ev := range app.Events.Since(mark, docker.ChannelStats) {
		var se docker.StatsEvent
		ev.Decode(t, &se)
		if ev.Window != window {
			continue
		}
		for _, s := range se.Samples {
			if s.ID == id {
				out = append(out, s)
			}
		}
	}
	return out
}

func sha256Hex(s string) string {
	sum := sha256.Sum256([]byte(s))
	return hex.EncodeToString(sum[:])
}

func waitUntil(t *testing.T, what string, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for !cond() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out waiting for %s", what)
		}
		time.Sleep(20 * time.Millisecond)
	}
}
