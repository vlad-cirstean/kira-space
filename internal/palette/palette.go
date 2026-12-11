// Package palette holds the storable colour names shared by every Go store. It mirrors
// packages/theme/src/colour.ts and packages/shared/domain/color.ts's paletteColorSchema.
package palette

import (
	"math"
	"sort"
	"strconv"
)

// taskHues is the identity palette in slot order (farthest-first), mirrored by
// packages/theme/src/colour.ts TASK_HUES.
var taskHues = [...]string{"red", "teal", "amber", "violet", "blue", "orange", "magenta", "green", "lime", "sky"}

const TaskSlots = len(taskHues)

// taskBandHex is each slot's rest band, mirroring the --kira-hue-<name>-band tokens in
// packages/theme/src/tokens.css; tests/unit/colour-palette.spec.ts fails on drift. Distances are
// OKLab between rest bands: what the board paints.
var taskBandHex = [...]string{"#3e1818", "#012926", "#271c02", "#271d3f", "#071f3a", "#3b1d04", "#311125", "#092a11", "#232600", "#002835"}

// slotDist is the OKLab distance between slot rest bands: hue, lightness and chroma together.
var slotDist = func() (m [TaskSlots][TaskSlots]float64) {
	var lab [TaskSlots][3]float64
	for i, h := range taskBandHex {
		lab[i] = oklab(h)
	}
	for i := range lab {
		for j := range lab {
			m[i][j] = math.Sqrt(math.Pow(lab[i][0]-lab[j][0], 2) + math.Pow(lab[i][1]-lab[j][1], 2) + math.Pow(lab[i][2]-lab[j][2], 2))
		}
	}
	return m
}()

func oklab(hex string) [3]float64 {
	var c [3]float64
	for k := range c {
		v, _ := strconv.ParseUint(hex[1+2*k:3+2*k], 16, 8)
		f := float64(v) / 255
		if f <= 0.04045 {
			c[k] = f / 12.92
		} else {
			c[k] = math.Pow((f+0.055)/1.055, 2.4)
		}
	}
	l := math.Cbrt(0.4122214708*c[0] + 0.5363325363*c[1] + 0.0514459929*c[2])
	m := math.Cbrt(0.2119034982*c[0] + 0.6806995451*c[1] + 0.1073969566*c[2])
	s := math.Cbrt(0.0883024619*c[0] + 0.2817188376*c[1] + 0.6299787005*c[2])
	return [3]float64{
		0.2104542553*l + 0.793617785*m - 0.0040720468*s,
		1.9779984951*l - 2.428592205*m + 0.4505937099*s,
		0.0259040371*l + 0.7827717662*m - 0.808675766*s,
	}
}

// SlotDistance is the perceptual distance between two task slots' rest bands.
func SlotDistance(a, b int) float64 { return slotDist[a][b] }

// statusColors is the task status palette in display order, mirrored by colour.ts STATUS_COLORS and
// ade_task_statuses.color's CHECK. Not identity hues.
var statusColors = [...]string{"grey", "red", "orange", "amber", "green", "cyan", "blue", "purple", "pink"}

// valid is every storable identity name: none, task hues, grey and legacy olive, cyan, indigo
// (shown as lime, sky, blue).
var valid = func() map[string]bool {
	m := map[string]bool{"none": true, "grey": true, "olive": true, "cyan": true, "indigo": true}
	for _, h := range taskHues {
		m[h] = true
	}
	return m
}()

// legacy maps retired identity names to the hue they paint as; config files may still carry them,
// so loaders call Normalize.
var legacy = map[string]string{"olive": "lime", "cyan": "sky", "indigo": "blue"}

// Normalize maps a retired identity name to its current hue; any other name passes through.
func Normalize(name string) string {
	if n, ok := legacy[name]; ok {
		return n
	}
	return name
}

func Valid(name string) bool { return valid[name] }

func ValidStatus(name string) bool {
	for _, c := range statusColors {
		if c == name {
			return true
		}
	}
	return false
}

func AutoRepoColor(n int) string {
	if n < 0 {
		n = -n
	}
	return taskHues[n%TaskSlots]
}

func Names() []string {
	out := make([]string, 0, len(valid))
	for n := range valid {
		out = append(out, n)
	}
	sort.Strings(out)
	return out
}
