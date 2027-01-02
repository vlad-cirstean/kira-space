package wirerecord

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"os"
	"os/user"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// Directions of a recorded value. Methods have args and result, events payload, stream messages
// toGo.
const (
	dirArgs    = "args"
	dirResult  = "result"
	dirPayload = "payload"
	dirToGo    = "toGo"
)

const (
	eventsFile  = "events.json"
	streamsFile = "streams.json"
	listCap     = 3
	stringCap   = 512
)

type key struct{ file, name, dir string }

type candidate struct {
	ok     bool
	filled int
	text   string
	value  any
}

func (c candidate) better(o candidate) bool {
	if c.ok != o.ok {
		return c.ok
	}
	if c.filled != o.filled {
		return c.filled > o.filled
	}
	return c.text < o.text
}

var (
	// secretKey names fields whose strings are masked, envKey maps whose values are.
	secretKey = regexp.MustCompile(`(?i)password|passphrase|secret|token|api_?key|private_?key|client_?key|ssl_?key|key_?pem|authorization|cookie`)
	envKey    = regexp.MustCompile(`(?i)^(env|environment|envvars)$`)
	// volatileKey names numbers that differ between runs.
	volatileKey = regexp.MustCompile(`(?i)(^|[a-z])(pid|port)$|(Ms|Millis|Nanos|Seconds)$|^(elapsed|duration|uptime|latency)`)
	tempPath    = regexp.MustCompile(`(?:/private)?/(?:tmp|var/folders/[^/]+/[^/]+/T)/(?:ksf\d+|Test[\w-]*\d+(?:/\d+)?|go-build\d+)`)
	loopback    = regexp.MustCompile(`(127\.0\.0\.1|localhost|\[::1\]):\d+`)
	// digest matches git object names and content hashes, stamp the time in a backup name.
	digest   = regexp.MustCompile(`(\b|_)(?:[0-9a-f]{32,64}|[0-9a-f]{16})\b`)
	stamp    = regexp.MustCompile(`\d{8}T\d{6}Z`)
	clock    = regexp.MustCompile(`\(\d{2}:\d{2}\)`)
	httpDate = regexp.MustCompile(`(Mon|Tue|Wed|Thu|Fri|Sat|Sun), \d{2} \w{3} \d{4} \d{2}:\d{2}:\d{2} GMT`)
)

// secretValues names the methods that carry a secret in a field called "value".
var secretValues = map[string]bool{
	"ApiConfigService.SetSecret":        true,
	"ConnectionConfigService.SetSecret": true,
	"ConnectionsService.Reveal":         true,
	"KeptVarsService.Reveal":            true,
	"KeptVarsService.RevealStaged":      true,
	"KeptVarsService.Value":             true,
	"VariablesService.Reveal":           true,
	"VariablesService.RevealHistory":    true,
}

type cleaner struct {
	root, repo string
	digests    map[string]int
	// secretValue masks every "value" string of the message being cleaned.
	secretValue bool
}

func (c *cleaner) str(s string) string {
	if c.root != "" {
		for _, sub := range []struct{ dir, as string }{
			{"work", "<work>"}, {"bin", "<bin>"}, {"fake", "<fake>"}, {"space", "<space>"}, {"home", "<home>"}, {"", "<tmp>"},
		} {
			s = strings.ReplaceAll(s, filepath.Join(c.root, sub.dir), sub.as)
		}
	}
	s = strings.ReplaceAll(s, c.repo, "<repo>")
	s = tempPath.ReplaceAllString(s, "<tmp>")
	s = loopback.ReplaceAllString(s, "$1:1")
	s = stamp.ReplaceAllString(s, "20240101T000000Z")
	s = clock.ReplaceAllString(s, "(00:00)")
	s = httpDate.ReplaceAllString(s, "Mon, 01 Jan 2024 00:00:00 GMT")
	s = digest.ReplaceAllStringFunc(s, func(m string) string {
		prefix := ""
		if m[0] == '_' {
			prefix, m = "_", m[1:]
		}
		if _, ok := c.digests[m]; !ok {
			c.digests[m] = len(c.digests) + 1
		}
		return prefix + fmt.Sprintf("%0*x", len(m), c.digests[m])
	})
	if len(s) > stringCap {
		s = strings.ToValidUTF8(s[:stringCap], "")
	}
	return s
}

// number fixes epochs and the other numbers a rerun would change, keeping zero as zero.
func number(name string, n json.Number) any {
	f, err := n.Float64()
	switch {
	case err != nil || f == 0:
		return n
	case f > 1.5e18 && f < 2.5e18:
		return json.Number("1700000000000000000")
	case f > 1.5e12 && f < 2.5e12:
		return json.Number("1700000000000")
	case f > 1.6e9 && f < 2.2e9:
		return json.Number("1700000000")
	case volatileKey.MatchString(name):
		return json.Number("1")
	}
	return n
}

// textual says whether v is a string or a list of strings, or with maps a map of them.
func textual(v any, maps bool) bool {
	switch x := v.(type) {
	case string:
		return true
	case []any:
		return !slices.ContainsFunc(x, func(e any) bool { return !textual(e, false) })
	case map[string]any:
		if !maps {
			return false
		}
		for _, e := range x {
			if !textual(e, false) {
				return false
			}
		}
		return true
	}
	return false
}

// collection is a textual list or map: a bare string under such a name is an environment's name.
func collection(v any) bool {
	_, bare := v.(string)
	return !bare && textual(v, true)
}

// clean walks v. name is the field that holds it; masked says every string below it is secret.
func (c *cleaner) clean(name string, v any, masked bool) any {
	switch x := v.(type) {
	case map[string]any:
		out := make(map[string]any, len(x))
		for _, k := range slices.Sorted(maps.Keys(x)) {
			secret := (secretKey.MatchString(k) || c.secretValue && k == "value") && textual(x[k], false) || envKey.MatchString(k) && collection(x[k])
			out[c.str(k)] = c.clean(k, x[k], masked || secret)
		}
		return out
	case []any:
		out := make([]any, min(len(x), listCap))
		for i := range out {
			out[i] = c.clean(name, x[i], masked)
		}
		return out
	case string:
		// A plan's order rev hashes random task ids.
		if name == "orderRev" && x != "" {
			return "<rev>"
		}
		if masked && x != "" {
			return "<masked>"
		}
		return c.str(x)
	case json.Number:
		return number(name, x)
	}
	return v
}

// filled counts the leaves that are not their type's zero value.
func filled(v any) int {
	switch x := v.(type) {
	case map[string]any:
		n := 0
		for _, e := range x {
			n += filled(e)
		}
		return n
	case []any:
		n := 0
		for _, e := range x {
			n += filled(e)
		}
		return n
	case nil:
		return 0
	case bool:
		if !x {
			return 0
		}
	case string:
		if x == "" {
			return 0
		}
	case float64:
		if x == 0 {
			return 0
		}
	}
	return 1
}

type collector struct {
	t    *testing.T
	repo string
	best map[key]candidate
}

// offer takes one value of k.
func (col *collector) offer(k key, ok bool, root string, raw []byte) {
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		col.t.Fatalf("%s %s: %v", k.name, k.dir, err)
	}
	c := &cleaner{root: root, repo: col.repo, digests: map[string]int{}, secretValue: secretValues[k.name]}
	// The argument list itself is never cut: its length is the method's arity.
	if list, isList := v.([]any); isList && k.dir == dirArgs {
		for i := range list {
			list[i] = c.clean("", list[i], false)
		}
	} else {
		v = c.clean("", v, false)
	}
	v = flowtest.NormalizeContract(col.t, v)
	text, err := json.Marshal(v)
	if err != nil {
		col.t.Fatal(err)
	}
	next := candidate{ok: ok, filled: filled(v), text: string(text), value: v}
	if have, found := col.best[k]; !found || next.better(have) {
		col.best[k] = next
	}
}

func serviceFile(method string) string {
	service, _, _ := strings.Cut(method, ".")
	return service + ".json"
}

func (col *collector) read(raw string) {
	paths, err := filepath.Glob(filepath.Join(raw, "*.jsonl"))
	if err != nil {
		col.t.Fatal(err)
	}
	for _, path := range paths {
		line, err := os.ReadFile(path)
		if err != nil {
			col.t.Fatal(err)
		}
		var r struct {
			K    string          `json:"k"`
			N    string          `json:"n"`
			OK   bool            `json:"ok"`
			Root string          `json:"root"`
			V    json.RawMessage `json:"v"`
		}
		// A process killed mid-write leaves a cut file.
		if json.Unmarshal(line, &r) != nil {
			continue
		}
		var k key
		switch r.K {
		case dirArgs, dirResult:
			k = key{serviceFile(r.N), r.N, r.K}
		case "event":
			k = key{eventsFile, r.N, dirPayload}
		default:
			k = key{streamsFile, r.N, r.K}
		}
		col.offer(k, r.OK, r.Root, r.V)
		if r.N == "adapterhost.requestFrame" {
			col.offerPayload(r.Root, r.V)
		}
	}
}

// requestPayloads is the type each engine request op decodes its payload into.
var requestPayloads = map[string]func() interface{ Validate() error }{
	"data:read":           func() interface{ Validate() error } { return &adapterhost.ReadRequestWire{} },
	"data:count":          func() interface{ Validate() error } { return &adapterhost.CountRequestWire{} },
	"data:invalidate":     func() interface{ Validate() error } { return &adapterhost.InvalidateRequestWire{} },
	"data:preview":        func() interface{ Validate() error } { return &adapterhost.PreviewRequestWire{} },
	"data:mutate":         func() interface{ Validate() error } { return &adapterhost.MutateRequestWire{} },
	"data:execute":        func() interface{ Validate() error } { return &adapterhost.ExecuteRequestWire{} },
	"data:objectDownload": func() interface{ Validate() error } { return &adapterhost.ObjectDownloadRequestWire{} },
}

// offerPayload takes a request frame's payload as its decoded type, since only the frame crosses
// the backend's pipes.
func (col *collector) offerPayload(root string, frame []byte) {
	var f struct {
		Op      string          `json:"op"`
		Payload json.RawMessage `json:"payload"`
	}
	if json.Unmarshal(frame, &f) != nil {
		return
	}
	payload, known := requestPayloads[f.Op]
	if !known {
		return
	}
	v := payload()
	if json.Unmarshal(f.Payload, v) != nil || v.Validate() != nil {
		return
	}
	b, err := json.Marshal(v)
	if err != nil {
		return
	}
	name := "adapterhost." + reflect.TypeOf(v).Elem().Name()
	col.offer(key{streamsFile, name, dirToGo}, true, root, b)
}

// carries says whether a value of type t holds anything: an empty struct does not.
func carries(t reflect.Type) bool {
	return t != nil && (t.Kind() != reflect.Struct || t.NumField() > 0)
}

// wanted lists every message and direction that carries data.
func wanted(methods []boundmethods.Method) []key {
	var out []key
	for _, m := range methods {
		name := m.FullName()
		if len(m.Params) > 0 {
			out = append(out, key{serviceFile(name), name, dirArgs})
		}
		if len(m.Results) > 0 && m.Results[0] != reflect.TypeFor[error]() {
			out = append(out, key{serviceFile(name), name, dirResult})
		}
	}
	for _, r := range bridge.BlockChannels {
		if carries(reflect.TypeOf(r.Payload)) {
			out = append(out, key{eventsFile, r.Name, dirPayload})
		}
	}
	for _, d := range doorValues() {
		out = append(out, d.key)
	}
	out = append(out, key{streamsFile, "adapterhost.requestFrame", dirToGo})
	for _, op := range []string{"Read", "Count", "Invalidate", "Preview", "Mutate", "Execute", "ObjectDownload"} {
		out = append(out, key{streamsFile, "adapterhost." + op + "RequestWire", dirToGo})
	}
	return out
}

type file map[string]map[string]any

func write(t *testing.T, root, raw string, methods []boundmethods.Method, only []string) {
	t.Helper()
	col := &collector{t: t, repo: root, best: map[key]candidate{}}
	col.read(raw)

	all := wanted(methods)
	for k, v := range samples {
		if !slices.Contains(all, k) {
			t.Fatalf("sample %s %s names nothing that carries data", k.name, k.dir)
		}
		// A sample stands in only where no flow produced a filled value.
		if have, found := col.best[k]; found && have.filled > 0 {
			continue
		}
		delete(col.best, k)
		b, err := json.Marshal(v)
		if err != nil {
			t.Fatalf("sample %s %s: %v", k.name, k.dir, err)
		}
		col.offer(k, true, "", b)
	}

	for _, d := range doorValues() {
		// A flow's value wins; the split run is the only one that has any.
		if have, found := col.best[d.key]; found && have.filled > 0 {
			continue
		}
		delete(col.best, d.key)
		b, err := json.Marshal(sample(d.typ))
		if err != nil {
			t.Fatalf("sample %s %s: %v", d.key.name, d.key.dir, err)
		}
		col.offer(d.key, true, "", b)
	}

	dir := filepath.Join(root, recordedDir)
	var stale []string
	if only == nil {
		stale = dropUnlisted(t, root, dir)
	}
	// A file is read first: events.json and streams.json also hold rows this command does not
	// write.
	files := map[string]file{}
	for _, k := range all {
		if only != nil && !slices.Contains(only, k.name) {
			continue
		}
		if files[k.file] == nil {
			files[k.file] = readFile(t, filepath.Join(dir, k.file))
		}
		delete(files[k.file], k.name)
	}
	// A file that lost a row is written again, even when nothing else in it was recorded.
	for _, name := range stale {
		if files[name] == nil {
			files[name] = readFile(t, filepath.Join(dir, name))
		}
	}
	missing := map[string][]string{}
	written := 0
	for _, k := range all {
		if only != nil && !slices.Contains(only, k.name) {
			continue
		}
		c, found := col.best[k]
		if !found {
			missing[k.dir] = append(missing[k.dir], k.name)
			continue
		}
		if files[k.file][k.name] == nil {
			files[k.file][k.name] = map[string]any{}
		}
		files[k.file][k.name][k.dir] = c.value
		written++
	}

	encoded := map[string][]byte{}
	for name, f := range files {
		encoded[name] = encodeFile(t, f)
		checkNoLocalNames(t, name, string(encoded[name]))
	}

	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	var paths []string
	for name, b := range encoded {
		path := filepath.Join(dir, name)
		if err := os.WriteFile(path, b, 0o644); err != nil {
			t.Fatal(err)
		}
		paths = append(paths, path)
	}
	format(t, root, paths)
	total := 0
	for dir, names := range missing {
		total += len(names)
		slices.Sort(names)
		t.Logf("no value, direction %s (%d): %s", dir, len(names), strings.Join(names, " "))
	}
	t.Logf("wrote %d files, %d messages and directions, %d without a value", len(files), written, total)
}

func readFile(t *testing.T, path string) file {
	t.Helper()
	f := file{}
	b, err := os.ReadFile(path)
	if os.IsNotExist(err) {
		return f
	}
	if err == nil {
		err = json.Unmarshal(b, &f)
	}
	if err != nil {
		t.Fatal(err)
	}
	return f
}

// registryRow is the file, name and direction of one row of the contract test's registry.
var registryRow = regexp.MustCompile(`"([^"]+\.json)",\s*"([^"]+)",\s*"([^"]+)",\s*rt::`)

// dropUnlisted removes the recorded values neither registry half lists and returns the files it
// changed. A core row this command cannot record stays, because the hand-kept half lists it.
func dropUnlisted(t *testing.T, root, dir string) []string {
	t.Helper()
	listed := map[key]bool{}
	for _, half := range []string{"generated.rs", "plain.rs"} {
		b, err := os.ReadFile(filepath.Join(root, registryDir, half))
		if err != nil {
			t.Fatal(err)
		}
		rows := registryRow.FindAllStringSubmatch(string(b), -1)
		// No row read would drop every value the half covers.
		if len(rows) == 0 {
			t.Fatalf("%s holds no recorded row", half)
		}
		for _, row := range rows {
			listed[key{row[1], row[2], row[3]}] = true
		}
	}
	paths, err := filepath.Glob(filepath.Join(dir, "*.json"))
	if err != nil {
		t.Fatal(err)
	}
	var changed []string
	for _, path := range paths {
		name, f, dropped := filepath.Base(path), readFile(t, path), false
		for message, directions := range f {
			for direction := range directions {
				if listed[key{name, message, direction}] {
					continue
				}
				t.Logf("dropped %s %s from %s", message, direction, name)
				delete(directions, direction)
				dropped = true
			}
			if len(directions) == 0 {
				delete(f, message)
			}
		}
		if dropped {
			if err := os.WriteFile(path, encodeFile(t, f), 0o644); err != nil {
				t.Fatal(err)
			}
			changed = append(changed, name)
		}
	}
	return changed
}

func encodeFile(t *testing.T, f file) []byte {
	t.Helper()
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(f); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

// checkNoLocalNames fails when text holds this machine's home directory, user or host name.
func checkNoLocalNames(t *testing.T, name, text string) {
	t.Helper()
	var banned []*regexp.Regexp
	word := func(s string) {
		// root and localhost name no one, and fixtures use both as account and server names.
		if len(s) > 1 && s != "root" && s != "localhost" {
			banned = append(banned, regexp.MustCompile(`\b`+regexp.QuoteMeta(s)+`\b`))
		}
	}
	if home, err := os.UserHomeDir(); err == nil && home != "/" {
		banned = append(banned, regexp.MustCompile(regexp.QuoteMeta(home)+`\b`))
	}
	if u, err := user.Current(); err == nil {
		word(u.Username)
	}
	if host, err := os.Hostname(); err == nil {
		word(host)
	}
	for _, re := range banned {
		if at := re.FindStringIndex(text); at != nil {
			t.Fatalf("%s holds a local name matching %s: …%s…", name, re, text[max(at[0]-80, 0):min(at[1]+40, len(text))])
		}
	}
}

// format leaves the files as the pre-commit biome check wants them.
func format(t *testing.T, root string, paths []string) {
	t.Helper()
	if len(paths) == 0 {
		return
	}
	var out bytes.Buffer
	argv := append([]string{filepath.Join(root, "node_modules/.bin/biome"), "format", "--write", "--files-max-size=16000000"}, paths...)
	exit, err := procgroup.RunSession(context.Background(), argv, procgroup.Opts{
		Dir: root, Stdout: &out, Stderr: &out, Timeout: 2 * time.Minute, Grace: time.Second,
	})
	if err != nil || exit.Code != 0 {
		t.Fatalf("biome format: %v, exit %d\n%s", err, exit.Code, out.String())
	}
}
