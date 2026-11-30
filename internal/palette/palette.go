// Package palette holds the storable colour names shared by every Go store. It mirrors
// packages/theme/src/colour.ts (identity hues and task status colours) and
// packages/shared/domain/color.ts's paletteColorSchema.
package palette

import "sort"

// taskHues is the identity palette in slot order (farthest-first), mirrored by
// packages/theme/src/colour.ts TASK_HUES.
var taskHues = [...]string{"red", "teal", "amber", "violet", "blue", "orange", "magenta", "green", "lime", "sky"}

// TaskSlots is the task colour slot count.
const TaskSlots = len(taskHues)

// statusColors is the task status palette in display order, mirrored by colour.ts STATUS_COLORS and
// ade_task_statuses.color's CHECK. Not identity hues.
var statusColors = [...]string{"grey", "red", "orange", "amber", "green", "cyan", "blue", "purple", "pink"}

// valid is every storable identity name: none, the task hues, grey, and the legacy olive, cyan,
// indigo (stored rows keep parsing; the frontend displays them as lime, sky, blue).
var valid = func() map[string]bool {
	m := map[string]bool{"none": true, "grey": true, "olive": true, "cyan": true, "indigo": true}
	for _, h := range taskHues {
		m[h] = true
	}
	return m
}()

// legacy maps retired identity names to the hue they paint as. Migration 0114 rewrites stored rows;
// config files may still carry the names, so loaders call Normalize.
var legacy = map[string]string{"olive": "lime", "cyan": "sky", "indigo": "blue"}

// Normalize maps a retired identity name to its current hue; any other name passes through.
func Normalize(name string) string {
	if n, ok := legacy[name]; ok {
		return n
	}
	return name
}

// Valid reports whether name is a storable identity colour.
func Valid(name string) bool { return valid[name] }

// ValidStatus reports whether name is a task status colour.
func ValidStatus(name string) bool {
	for _, c := range statusColors {
		if c == name {
			return true
		}
	}
	return false
}

// AutoRepoColor returns the default colour for the repo at sort position n.
func AutoRepoColor(n int) string {
	if n < 0 {
		n = -n
	}
	return taskHues[n%TaskSlots]
}

// Names lists every storable identity colour, sorted.
func Names() []string {
	out := make([]string, 0, len(valid))
	for n := range valid {
		out = append(out, n)
	}
	sort.Strings(out)
	return out
}
