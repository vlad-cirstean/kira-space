package wirerecord

import (
	"encoding/json"
	"slices"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// The recording machine's daemon may hold anything, so only what a flow created is recorded, and
// the facts about the engine and its host are constants.

const (
	ownName     = "kira-flow-"
	ownTag      = "kira-flowtest-"
	fixedMemory = json.Number("8589934592")
	fixedSize   = json.Number("1024")
	one         = json.Number("1")
	zero        = json.Number("0")
)

var engineFacts = map[string]any{
	"apiVersion": "1.51", "arch": "x86_64", "cpus": json.Number("4"), "kernelVersion": "6.0.0",
	"memTotal": fixedMemory, "operatingSystem": "Docker Engine", "os": "linux", "version": "29.0.0",
	"containers": one, "running": one, "paused": zero, "stopped": zero, "images": one,
}

func own(v any) bool {
	s, _ := v.(string)
	return strings.HasPrefix(s, ownName)
}

// keep drops the elements of a list of objects that want refuses.
func keep(v any, want func(map[string]any) bool) any {
	list, ok := v.([]any)
	if !ok {
		return v
	}
	return slices.DeleteFunc(list, func(e any) bool {
		m, ok := e.(map[string]any)
		return !ok || !want(m)
	})
}

func ownUsers(m map[string]any) []any {
	users, _ := m["usedBy"].([]any)
	return slices.DeleteFunc(users, func(u any) bool { return !own(u) })
}

// publishOne gives the first container a port: no flow publishes one, and the data must hold the type.
func publishOne(v any) {
	list, _ := v.([]any)
	if len(list) == 0 {
		return
	}
	if m, ok := list[0].(map[string]any); ok {
		m["ports"] = []any{map[string]any{"ip": "0.0.0.0", "privatePort": one, "publicPort": one, "type": "tcp"}}
	}
}

func builtinRank(v any) int {
	if m, ok := v.(map[string]any); ok && m["builtin"] == true {
		return 1
	}
	return 0
}

func keepImage(m map[string]any) bool {
	tags, _ := m["tags"].([]any)
	tags = slices.DeleteFunc(tags, func(t any) bool {
		s, _ := t.(string)
		return s != flowharness.Image && !strings.HasPrefix(s, ownTag)
	})
	m["tags"], m["size"], m["containers"] = tags, fixedSize, one
	return len(tags) > 0
}

// scrubDocker rewrites one decoded value of the message name.
func scrubDocker(name string, v any) any {
	switch name {
	case "DockerService.Containers":
		v = keep(v, func(m map[string]any) bool { return own(m["name"]) })
		publishOne(v)
	case "DockerService.Images":
		v = keep(v, keepImage)
	case "DockerService.Volumes":
		v = keep(v, func(m map[string]any) bool {
			labels, _ := m["labels"].(map[string]any)
			_, labelled := labels[flowharness.LabelKey]
			m["usedBy"] = ownUsers(m)
			return labelled || own(m["name"])
		})
	case "DockerService.Networks":
		v = keep(v, func(m map[string]any) bool {
			users := ownUsers(m)
			m["usedBy"], m["containers"] = users, json.Number(strconv.Itoa(len(users)))
			return m["builtin"] == true || own(m["name"])
		})
		// Own networks go first, so the list cap keeps one with users.
		if list, ok := v.([]any); ok {
			slices.SortStableFunc(list, func(a, b any) int { return builtinRank(a) - builtinRank(b) })
		}
	case "DockerService.RestoreState", "kira:docker:restore":
		if m, ok := v.(map[string]any); ok {
			m["items"] = keep(m["items"], func(i map[string]any) bool { return own(i["name"]) })
		}
	case "DockerService.DiskUsage":
		scrubDiskUsage(v)
	}
	scrubHost(v)
	return v
}

func scrubDiskUsage(v any) {
	m, ok := v.(map[string]any)
	if !ok {
		return
	}
	for _, k := range []string{"images", "containers", "volumes", "buildCache"} {
		m[k] = map[string]any{"count": one, "active": one, "size": fixedSize, "reclaimable": fixedSize}
	}
	m["total"] = json.Number("4096")
	m["volumeSizes"] = keep(m["volumeSizes"], func(e map[string]any) bool { return own(e["name"]) })
}

// scrubHost fixes the host's facts wherever an engine report or a stats sample holds them.
func scrubHost(v any) {
	switch x := v.(type) {
	case []any:
		for _, e := range x {
			scrubHost(e)
		}
	case map[string]any:
		if _, engine := x["kernelVersion"]; engine {
			for k := range x {
				if fact, ok := engineFacts[k]; ok {
					x[k] = fact
				}
			}
			return
		}
		if _, sample := x["memLimit"]; sample {
			x["memLimit"], x["memPercent"] = fixedMemory, json.Number("0.5")
		}
		for _, e := range x {
			scrubHost(e)
		}
	}
}
