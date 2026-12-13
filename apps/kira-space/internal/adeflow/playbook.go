package adeflow

import (
	"bytes"
	_ "embed"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"unicode/utf8"

	"github.com/yuin/goldmark/v2/ast"
	"github.com/yuin/goldmark/v2/parser"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

//go:embed playbooks_intro.md
var playbooksIntro string

var playbookNamePattern = regexp.MustCompile(`^[a-z0-9][a-z0-9_-]*\.md$`)

const playbookTemplate = `# %s

What this playbook is for and when to use it.

## First phase

What to do and why.

Done when: the outcome that ends this phase.
`

// Playbooks lists, reads and writes markdown playbooks in the workflows folder. A playbook is read
// by the orchestrator, never run or checked by Kira: Kira parses its title, its phase titles and
// each phase's first paragraph and "Done when:" lines.
type Playbooks struct {
	r    *Reader
	wmu  sync.Mutex // serializes the create methods
	once sync.Once
	f    *configfs.Folder[adewire.Playbook]
}

// Playbooks returns the markdown playbook store over the reader's folder.
func (r *Reader) Playbooks() *Playbooks {
	r.pbOnce.Do(func() { r.pb = &Playbooks{r: r} })
	return r.pb
}

func (p *Playbooks) folder() *configfs.Folder[adewire.Playbook] {
	p.once.Do(func() {
		p.f = &configfs.Folder[adewire.Playbook]{
			Dir:        p.r.Dir,
			Ext:        ".md",
			Name:       playbookNamePattern,
			Decode:     decodePlaybook,
			Projection: &memProjection{m: map[string]string{}},
			Now:        p.r.Now,
		}
	})
	return p.f
}

func decodePlaybook(file string, src []byte) (adewire.Playbook, *configfs.Problem) {
	stem := strings.TrimSuffix(file, ".md")
	if !utf8.Valid(src) {
		return adewire.Playbook{}, &configfs.Problem{Message: "The playbook is not UTF-8 text."}
	}
	pb := adewire.Playbook{ID: stem, Name: stem, Phases: []string{}}
	doc := parser.New().Parse(src)
	named := false
	// heads are the level 1 and 2 headings in order: a phase body runs to the next one.
	type head struct {
		level      int
		title      string
		start, end int
	}
	var heads []head
	_ = ast.Walk(doc, func(n ast.Node, entering bool) (ast.WalkStatus, error) {
		h, ok := n.(*ast.Heading)
		if !ok || !entering {
			return ast.WalkContinue, nil
		}
		if h.Parent() != nil && h.Parent().Kind() != ast.KindDocument {
			return ast.WalkSkipChildren, nil
		}
		title := headingTitle(src, h)
		switch {
		case title == "":
		case h.Level == 1 && !named:
			pb.Name, named = title, true
			heads = append(heads, head{1, title, h.Pos(), lineEnd(src, h.Pos())})
		case h.Level == 1:
			heads = append(heads, head{1, title, h.Pos(), lineEnd(src, h.Pos())})
		case h.Level == 2:
			pb.Phases = append(pb.Phases, title)
			heads = append(heads, head{2, title, h.Pos(), lineEnd(src, h.Pos())})
		}
		return ast.WalkSkipChildren, nil
	})
	for i, h := range heads {
		if h.level != 2 {
			continue
		}
		stop := len(src)
		if i+1 < len(heads) {
			stop = heads[i+1].start
		}
		pb.Bodies = append(pb.Bodies, phaseBodyOf(h.title, string(src[h.end:stop])))
	}
	return pb, nil
}

// lineEnd is the offset just past the line that starts at from.
func lineEnd(src []byte, from int) int {
	if i := bytes.IndexByte(src[from:], '\n'); i >= 0 {
		return from + i + 1
	}
	return len(src)
}

// phaseBodyOf takes a phase's first paragraph and its "Done when:" lines out of the text under its
// heading.
func phaseBodyOf(title, text string) adewire.PhaseBody {
	pb := adewire.PhaseBody{Title: title}
	var intro []string
	inIntro := true
	for _, line := range strings.Split(text, "\n") {
		line = strings.TrimSpace(line)
		if rest, ok := strings.CutPrefix(line, "Done when:"); ok {
			if rest = strings.TrimSpace(rest); rest != "" {
				pb.DoneWhen = append(pb.DoneWhen, rest)
			}
			inIntro = false
			continue
		}
		switch {
		case line == "" && len(intro) > 0:
			inIntro = false
		case line != "" && inIntro:
			intro = append(intro, line)
		}
	}
	pb.Intro = strings.Join(intro, " ")
	return pb
}

// headingTitle is the heading's source line without ATX markers.
func headingTitle(src []byte, h *ast.Heading) string {
	line := string(src[h.Pos():])
	if i := strings.IndexByte(line, '\n'); i >= 0 {
		line = line[:i]
	}
	line = strings.TrimSpace(line)
	if h.HeadingKind == ast.HeadingKindATX {
		line = strings.TrimSpace(strings.TrimLeft(line, "#"))
		if t := strings.TrimRight(line, "#"); t != line && (t == "" || t[len(t)-1] == ' ') {
			line = strings.TrimSpace(t)
		}
	}
	return line
}

func toPlaybookEntry(e configfs.Entry[adewire.Playbook]) adewire.PlaybookEntry {
	out := adewire.PlaybookEntry{FileName: e.File, Path: e.Path, Hash: e.Hash, Playbook: e.Value}
	if e.Problem != nil {
		out.Error = &adewire.WorkflowError{Line: e.Problem.Line, Message: e.Problem.Message}
	}
	return out
}

// List reads every playbook file, sorted by name; a file whose name cannot be saved is ignored.
func (p *Playbooks) List() []adewire.PlaybookEntry {
	out := make([]adewire.PlaybookEntry, 0)
	for _, e := range p.folder().List() {
		if playbookNamePattern.MatchString(e.File) {
			out = append(out, toPlaybookEntry(e))
		}
	}
	return out
}

func (p *Playbooks) entry(file string) (adewire.PlaybookEntry, error) {
	e, ok := p.folder().Get(file)
	if !ok {
		return adewire.PlaybookEntry{}, fmt.Errorf("adeflow: %s vanished after write", file)
	}
	return toPlaybookEntry(e), nil
}

// Text returns one playbook file's raw text.
func (p *Playbooks) Text(file string) (adewire.PlaybookText, error) {
	src, hash, err := p.folder().Read(file)
	if err != nil {
		switch {
		case os.IsNotExist(err):
			return adewire.PlaybookText{}, invalidf("playbook %s does not exist", file)
		case errors.Is(err, configfs.ErrTooLarge):
			return adewire.PlaybookText{}, invalidf("the playbook file is larger than 1 MiB")
		}
		return adewire.PlaybookText{}, err
	}
	return adewire.PlaybookText{FileName: file, Path: filepath.Join(p.r.Dir, file), Text: string(src), Hash: hash}, nil
}

// Resolve finds the playbook a workflow.pick value names: the file stem exactly, else the one
// playbook whose name equals it ignoring case. ok is false for none or several.
func (p *Playbooks) Resolve(pick string) (adewire.Playbook, bool) {
	pick = strings.TrimSpace(strings.TrimSuffix(pick, ".md"))
	var byName []adewire.Playbook
	for _, e := range p.List() {
		if e.Playbook == nil {
			continue
		}
		if e.Playbook.ID == pick {
			return *e.Playbook, true
		}
		if strings.EqualFold(e.Playbook.Name, pick) {
			byName = append(byName, *e.Playbook)
		}
	}
	if len(byName) == 1 {
		return byName[0], true
	}
	return adewire.Playbook{}, false
}

// Save writes text as the file's content; baseHash, when set, must match the current text.
func (p *Playbooks) Save(file, baseHash, text string) (adewire.PlaybookEntry, error) {
	e, err := p.folder().Save(file, baseHash, []byte(text))
	if err != nil {
		return adewire.PlaybookEntry{}, err
	}
	return toPlaybookEntry(e), nil
}

func (p *Playbooks) taken(stem string) bool {
	_, err := fileservice.Host().Lstat(filepath.Join(p.r.Dir, stem+".md"))
	return err == nil
}

// create writes a new playbook under the caller's lock.
func (p *Playbooks) create(stem, text string) (adewire.PlaybookEntry, error) {
	file := stem + ".md"
	if err := fileservice.Host().WriteFile(filepath.Join(p.r.Dir, file), []byte(text), 0o644); err != nil {
		return adewire.PlaybookEntry{}, err
	}
	return p.entry(file)
}

// New creates a playbook from the template; the file name is the name's slug, suffixed -2, -3 when
// taken.
func (p *Playbooks) New(name string) (adewire.PlaybookEntry, error) {
	name = strings.TrimSpace(name)
	if name == "" || len(name) > 80 || strings.ContainsAny(name, "\r\n") {
		return adewire.PlaybookEntry{}, invalidf("name must be 1 to 80 characters on one line")
	}
	p.wmu.Lock()
	defer p.wmu.Unlock()
	return p.create(freeStem(slug(name, "playbook"), p.taken), fmt.Sprintf(playbookTemplate, name))
}

// Import adds the file at srcPath as a playbook: a .md file is copied as is, a workflow YAML file
// is converted. An existing target is refused.
func (p *Playbooks) Import(srcPath string) (adewire.PlaybookEntry, error) {
	if !filepath.IsAbs(srcPath) {
		return adewire.PlaybookEntry{}, invalidf("path must be absolute")
	}
	info, err := fileservice.Host().Stat(srcPath)
	if err != nil || !info.Mode.IsRegular() {
		return adewire.PlaybookEntry{}, invalidf("%s is not a readable file", srcPath)
	}
	if info.Size > maxYamlBytes {
		return adewire.PlaybookEntry{}, invalidf("the file is larger than 1 MiB")
	}
	src, err := fileservice.Host().ReadFile(srcPath)
	if err != nil {
		return adewire.PlaybookEntry{}, invalidf("cannot read %s: %v", srcPath, err)
	}
	base := filepath.Base(srcPath)
	var stem, text string
	switch ext := strings.ToLower(filepath.Ext(base)); ext {
	case ".md":
		stem, text = slug(strings.TrimSuffix(base, filepath.Ext(base)), "playbook"), string(src)
	case ".yaml", ".yml":
		wf, werr := ParseWith(src, p.r.Steps.lookup())
		if werr != nil {
			if werr.Line > 0 {
				return adewire.PlaybookEntry{}, invalidf("fix line %d of the workflow first: %s", werr.Line, werr.Message)
			}
			return adewire.PlaybookEntry{}, invalidf("fix the workflow first: %s", werr.Message)
		}
		stem, text = wf.ID, string(WorkflowToPlaybook(wf))
	default:
		return adewire.PlaybookEntry{}, invalidf("%s is not a .md, .yaml or .yml file", base)
	}
	p.wmu.Lock()
	defer p.wmu.Unlock()
	if p.taken(stem) {
		return adewire.PlaybookEntry{}, invalidf("%s.md already exists in the workflows folder", stem)
	}
	return p.create(stem, text)
}

// WorkflowToPlaybook renders a workflow as playbook text: one phase per step, in order.
func WorkflowToPlaybook(wf adewire.Workflow) []byte {
	var b strings.Builder
	fmt.Fprintf(&b, "# %s\n\nImported from the workflow `%s`. Follow the phases in order unless the work calls for another path.\n", wf.Name, wf.ID)
	for _, s := range wf.Steps {
		fmt.Fprintf(&b, "\n## %s\n\n%s\n", s.Name, phaseBody(s))
		var tail []string
		var done []string
		for _, r := range s.Results {
			if r.OK && r.Description != "" {
				done = append(done, r.Description)
			}
		}
		if len(done) > 0 {
			tail = append(tail, "Done when: "+strings.Join(done, "; "))
		}
		if s.Status != "" {
			tail = append(tail, "Status: "+s.Status)
		}
		if s.Skip {
			tail = append(tail, "Optional.")
		}
		if len(tail) > 0 {
			b.WriteString("\n" + strings.Join(tail, "\n") + "\n")
		}
	}
	return []byte(b.String())
}

func phaseBody(s adewire.WorkflowStep) string {
	var body string
	switch s.Kind {
	case adewire.KindScript:
		fence := strings.Repeat("`", max(3, longestRun(s.Command, '`')+1))
		return "Run:\n\n" + fence + "\n" + strings.TrimRight(s.Command, "\n") + "\n" + fence
	case adewire.KindReview:
		return "Review the work so far and send findings back."
	case adewire.KindManual:
		body = "Ask the user to do this phase."
		if s.Session {
			body = "Work on this phase with the user."
		}
	}
	if s.Prompt != "" {
		body = strings.TrimRight(s.Prompt, "\n")
	} else if s.SmartScript != "" {
		body = "Run the smart script `" + s.SmartScript + "`."
	}
	if s.PromptExtra != "" {
		body += "\n\n" + strings.TrimRight(s.PromptExtra, "\n")
	}
	return body
}

func longestRun(s string, c byte) int {
	best, cur := 0, 0
	for i := 0; i < len(s); i++ {
		if s[i] == c {
			cur++
			best = max(best, cur)
		} else {
			cur = 0
		}
	}
	return best
}

// PlaybookDocModel is the playbooks section of the folder's AGENTS.md.
func PlaybookDocModel() configfs.DocModel {
	return configfs.DocModel{
		App:     "Space",
		Title:   "Playbooks",
		Intro:   playbooksIntro,
		Pattern: "<id>.md",
		Format:  "Markdown",
	}
}
