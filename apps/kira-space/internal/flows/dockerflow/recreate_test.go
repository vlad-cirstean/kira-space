package dockerflow

import (
	"context"
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
	"github.com/moby/moby/api/types/container"
	"github.com/moby/moby/api/types/network"
	"github.com/moby/moby/client"
)

// rawInspect is the engine's answer with what a new container cannot share taken out: id, names,
// times, live state and addresses. Empty values read as null.
func rawInspect(t *testing.T, d *rig.Docker, id string) map[string]any {
	t.Helper()
	res, err := d.Cli.ContainerInspect(context.Background(), id, client.ContainerInspectOptions{})
	if err != nil {
		t.Fatal(err)
	}
	var out map[string]any
	if err := json.Unmarshal(res.Raw, &out); err != nil {
		t.Fatal(err)
	}
	for _, key := range []string{"Id", "Name", "Created", "State", "RestartCount", "ResolvConfPath", "HostnamePath", "HostsPath", "LogPath", "GraphDriver", "Storage"} {
		delete(out, key)
	}
	mounts, _ := out["Mounts"].([]any)
	slices.SortFunc(mounts, func(a, b any) int {
		dest := func(m any) string { s, _ := m.(map[string]any)["Destination"].(string); return s }
		return strings.Compare(dest(a), dest(b))
	})
	networks := map[string]any{}
	settings, _ := out["NetworkSettings"].(map[string]any)
	all, _ := settings["Networks"].(map[string]any)
	for name, v := range all {
		endpoint := v.(map[string]any)
		aliases, _ := endpoint["Aliases"].([]any)
		aliases = slices.DeleteFunc(slices.Clone(aliases), func(a any) bool { return strings.HasPrefix(id, a.(string)) })
		networks[name] = map[string]any{
			"Aliases": aliases, "IPAMConfig": endpoint["IPAMConfig"], "Links": endpoint["Links"],
			"DriverOpts": endpoint["DriverOpts"], "NetworkID": endpoint["NetworkID"],
		}
	}
	out["NetworkSettings"] = networks
	return emptyAsNull(out).(map[string]any)
}

func emptyAsNull(v any) any {
	switch t := v.(type) {
	case map[string]any:
		for k, e := range t {
			t[k] = emptyAsNull(e)
		}
		if len(t) == 0 {
			return nil
		}
	case []any:
		for i, e := range t {
			t[i] = emptyAsNull(e)
		}
		if len(t) == 0 {
			return nil
		}
	}
	return v
}

func TestRecreateKeepsEveryField(t *testing.T) {
	app, d := boot(t)
	_, first := d.Network("rare")
	_, second := d.Network("rare2")
	stop, pids := 1, int64(200)
	name := d.Prefix() + "rare"
	id := d.RunNamed(name, container.Config{
		Cmd: []string{"sleep", "300"}, StopTimeout: &stop, Hostname: "rare-host",
		Healthcheck: &container.HealthConfig{Test: []string{"CMD", "true"}, Interval: 5_000_000_000, Retries: 4},
	}, &container.HostConfig{
		NetworkMode: container.NetworkMode(first),
		Sysctls:     map[string]string{"net.core.somaxconn": "511"},
		Resources: container.Resources{
			PidsLimit: &pids,
			Ulimits:   []*container.Ulimit{{Name: "nofile", Soft: 512, Hard: 1024}},
			Devices:   []container.DeviceMapping{{PathOnHost: "/dev/null", PathInContainer: "/dev/kira-null", CgroupPermissions: "rw"}},
		},
		LogConfig:   container.LogConfig{Type: "json-file", Config: map[string]string{"max-size": "1m", "max-file": "2"}},
		Tmpfs:       map[string]string{"/scratch": "size=1m,mode=1770"},
		SecurityOpt: []string{"no-new-privileges"},
	}, map[string]string{"edit": "1"})
	if _, err := d.Cli.NetworkConnect(context.Background(), second, client.NetworkConnectOptions{
		Container: id, EndpointConfig: &network.EndpointSettings{Aliases: []string{"rare-alias"}},
	}); err != nil {
		t.Fatal(err)
	}

	before := rawInspect(t, d, id)
	spec, err := app.W.Docker.ContainerEditSpec(docker.IDArgs{ID: id})
	if err != nil {
		t.Fatal(err)
	}
	spec.Recreate.Labels["edit"] = "2"
	result, err := app.W.Docker.RecreateContainer(docker.RecreateArgs{ID: id, BaseHash: spec.BaseHash, InPlace: spec.InPlace, Recreate: spec.Recreate})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = d.Cli.ContainerRemove(context.Background(), result.ID, client.ContainerRemoveOptions{Force: true})
	})

	before["Config"].(map[string]any)["Labels"].(map[string]any)["edit"] = "2"
	want, _ := json.MarshalIndent(before, "", " ")
	got, _ := json.MarshalIndent(rawInspect(t, d, result.ID), "", " ")
	if string(got) != string(want) {
		t.Fatalf("inspect after recreate:\n%s\nbefore, with the edited label:\n%s", got, want)
	}
}
