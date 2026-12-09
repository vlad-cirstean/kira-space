package environments

import (
	"errors"
	"fmt"
	"strings"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

// Op names one change a VariableEdit makes.
const (
	OpSet      = "set"
	OpUnset    = "unset"
	OpRename   = "rename"
	OpLock     = "lock"
	OpUnlock   = "unlock"
	OpDescribe = "describe"
	OpShare    = "share"
	OpMove     = "move"
)

// The two kinds of variable file, as VariableEdit.Scope names their owner.
const (
	KindCollection  = "collection"
	KindEnvironment = "environment"
)

var (
	ErrVariableGone = errors.New("environments: the variable is not in the file")
	ErrVariableKind = errors.New("environments: the variable holds the other kind of value")
	ErrUnconfirmed  = errors.New("environments: unlocking a secret needs the user's confirmation")
	ErrEditInvalid  = errors.New("environments: invalid variable edit")
	// ErrSecretStoreOff marks a secret value that cannot be sealed because the secret store is
	// unavailable.
	ErrSecretStoreOff = errors.New("environments: the secret store is not available")
)

// OwnerKey names one variable owner.
type OwnerKey struct{ Scope, ID string }

// VariableEdit is one change to one variable; pointer fields tell "not sent" from empty.
type VariableEdit struct {
	Scope   string `json:"scope"`
	OwnerID string `json:"ownerId"`
	Op      string `json:"op"`
	Name    string `json:"name"`
	NewName string `json:"newName,omitempty"`
	// Value is a plain variable's value (set).
	Value *string `json:"value,omitempty"`
	// SecretValue is sealed, never written to the file.
	SecretValue *string `json:"secretValue,omitempty"`
	// Description is the new description; empty removes it.
	Description *string `json:"description,omitempty"`
	// Agent and AgentHosts are the share state.
	Agent      *bool    `json:"agent,omitempty"`
	AgentHosts []string `json:"agentHosts,omitempty"`
	// Before names the variable a move precedes; empty moves last.
	Before string `json:"before,omitempty"`
	// Confirmed is the user's go-ahead after the reveal gate (unlock).
	Confirmed bool `json:"confirmed,omitempty"`
}

// VariableFiles is one store of variable files as the edit engine reads and writes them.
type VariableFiles interface {
	// Kind is KindCollection or KindEnvironment.
	Kind() string
	// Ext is the file suffix of the kind.
	Ext() string
	// Locked runs fn holding the store's lock, then reports what fn changed.
	Locked(fn func() error) error
	// FileOf maps an owner row id to its file name.
	FileOf(ownerID string) (string, error)
	// Check refuses a file that is missing, broken or partly loaded; under the lock.
	Check(file string) error
	Read(file string) (src []byte, hash string, err error)
	// Decode validates a rewritten file.
	Decode(file string, out []byte) *configfs.Problem
	// Save writes text built on baseHash and returns the new hash; under the lock.
	Save(file, baseHash, text string) (hash string, err error)
	Secrets() *Secrets
	// SecretNames lists the saved secret names and the names the rows reference.
	SecretNames() (saved []string, referenced map[string]bool, err error)
	// Changed reports one owner's variables as written.
	Changed(OwnerKey)
}

type secretPut struct{ name, value string }

type pendingWrite struct {
	file   string
	hash   string
	before string
	out    []byte
}

// VariablePlan is one store's edits worked out and validated, not yet written.
type VariablePlan struct {
	files    VariableFiles
	writes   []pendingWrite
	puts     []secretPut
	release  []string
	owners   []OwnerKey
	existing map[string]bool
	// taken holds every secret name in use or queued, for FreeName.
	taken map[string]bool
}

// PlanEdits validates every edit against its file and returns the plan; nothing is written. Every
// edit's Scope is f's kind, and a broken file gives BrokenError.
func PlanEdits(f VariableFiles, edits []VariableEdit) (*VariablePlan, error) {
	if len(edits) == 0 {
		return nil, nil
	}
	type target struct {
		file  string
		key   OwnerKey
		edits []VariableEdit
	}
	var order []OwnerKey
	byOwner := map[OwnerKey]*target{}
	for _, e := range edits {
		if e.Scope != f.Kind() {
			return nil, fmt.Errorf("%w: scope %q", ErrEditInvalid, e.Scope)
		}
		key := OwnerKey{Scope: e.Scope, ID: e.OwnerID}
		t, ok := byOwner[key]
		if !ok {
			file, err := f.FileOf(e.OwnerID)
			if err != nil {
				return nil, err
			}
			t = &target{file: file, key: key}
			byOwner[key] = t
			order = append(order, key)
		}
		t.edits = append(t.edits, e)
	}
	plan := &VariablePlan{files: f, taken: map[string]bool{}, existing: map[string]bool{}}
	err := f.Locked(func() error {
		names, referenced, err := f.SecretNames()
		if err != nil {
			return err
		}
		for _, name := range names {
			plan.taken[name], plan.existing[name] = true, true
		}
		for name := range referenced {
			plan.taken[name] = true
		}
		for _, key := range order {
			t := byOwner[key]
			out, err := plan.applyFile(t.file, t.edits)
			if err != nil {
				return err
			}
			src, hash, err := f.Read(t.file)
			if err != nil {
				return err
			}
			plan.writes = append(plan.writes, pendingWrite{file: t.file, hash: hash, before: string(src), out: out})
			plan.owners = append(plan.owners, key)
		}
		if len(plan.puts) > 0 && !f.Secrets().Status().Available {
			return ErrSecretStoreOff
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	return plan, nil
}

// Commit seals the secrets and writes the files; a failed call restores written files and old
// secret values and deletes a new secret unless a file still names it. undo restores a committed
// plan when a later plan of the same batch fails.
func (p *VariablePlan) Commit() (undo func(), err error) {
	if p == nil {
		return func() {}, nil
	}
	f := p.files
	j := &secretJournal{f: f, existing: p.existing, olds: map[string]string{}}
	var saved []pendingWrite
	var hashes []string
	err = f.Locked(func() error {
		if err := j.seal(p.puts); err != nil {
			return err
		}
		for _, w := range p.writes {
			hash, err := f.Save(w.file, w.hash, string(w.out))
			if err != nil {
				j.undo(saved, hashes)
				return err
			}
			saved = append(saved, w)
			hashes = append(hashes, hash)
		}
		for _, key := range p.owners {
			f.Changed(key)
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	return func() { _ = f.Locked(func() error { j.undo(saved, hashes); return nil }) }, nil
}

// Release deletes each secret a removed or unlocked variable named, once no row references it.
func (p *VariablePlan) Release() error {
	if p == nil || len(p.release) == 0 {
		return nil
	}
	return p.files.Locked(func() error {
		_, referenced, err := p.files.SecretNames()
		if err != nil {
			return err
		}
		for _, name := range p.release {
			if !referenced[name] {
				if err := p.files.Secrets().Delete(name); err != nil {
					return fmt.Errorf("environments: release secret: %w", err)
				}
			}
		}
		return nil
	})
}

// CommitPlans commits every non-nil plan in order or none: a failing commit undoes the ones before
// it. Released secrets go last, once every file is written.
func CommitPlans(plans ...*VariablePlan) error {
	var undos []func()
	for _, p := range plans {
		if p == nil {
			continue
		}
		undo, err := p.Commit()
		if err != nil {
			for i := len(undos) - 1; i >= 0; i-- {
				undos[i]()
			}
			return err
		}
		undos = append(undos, undo)
	}
	for _, p := range plans {
		if err := p.Release(); err != nil {
			return err
		}
	}
	return nil
}

type secretJournal struct {
	f        VariableFiles
	existing map[string]bool
	olds     map[string]string
	sealed   []string
}

func (j *secretJournal) seal(puts []secretPut) error {
	sec := j.f.Secrets()
	for _, p := range puts {
		if j.existing[p.name] {
			if _, kept := j.olds[p.name]; !kept {
				old, err := sec.Reveal(p.name)
				if err != nil && !errors.Is(err, configfs.ErrSecretMissing) {
					j.undo(nil, nil)
					return fmt.Errorf("environments: read secret: %w", err)
				}
				if err == nil {
					j.olds[p.name] = old
				}
			}
		}
		if err := sec.Put(p.name, p.value); err != nil {
			j.undo(nil, nil)
			return fmt.Errorf("environments: seal secret: %w", err)
		}
		j.sealed = append(j.sealed, p.name)
	}
	return nil
}

func (j *secretJournal) undo(saved []pendingWrite, hashes []string) {
	for i, w := range saved {
		_, _ = j.f.Save(w.file, hashes[i], w.before)
	}
	_, referenced, err := j.f.SecretNames()
	if err != nil {
		// References unknown: keep every new secret.
		referenced = map[string]bool{}
		for _, name := range j.sealed {
			referenced[name] = true
		}
	}
	sec := j.f.Secrets()
	for _, name := range j.sealed {
		switch old, had := j.olds[name]; {
		case had:
			_ = sec.Put(name, old)
		case !j.existing[name] && !referenced[name]:
			_ = sec.Delete(name)
		}
	}
}

// applyFile applies one file's edits and validates the result.
func (p *VariablePlan) applyFile(file string, edits []VariableEdit) ([]byte, error) {
	f := p.files
	if err := f.Check(file); err != nil {
		return nil, err
	}
	src, _, err := f.Read(file)
	if err != nil {
		return nil, err
	}
	doc, root, err := configfs.ParseMapping(src)
	if err != nil {
		return nil, err
	}
	stem, _ := StemOf(file, f.Ext())
	for _, e := range edits {
		if err := p.applyOne(root, stem, e); err != nil {
			return nil, err
		}
	}
	out, err := configfs.EncodeYAML(doc)
	if err != nil {
		return nil, err
	}
	if prob := f.Decode(file, out); prob != nil {
		return nil, &configfs.InvalidError{Problem: prob}
	}
	return out, nil
}

func variablesSeq(root *yaml.Node, create bool) *yaml.Node {
	if i := configfs.MapIndex(root, "variables"); i >= 0 {
		n := root.Content[i]
		if n.Kind == yaml.SequenceNode {
			n.Style &^= yaml.FlowStyle
			return n
		}
		if !create {
			return nil
		}
		seq := &yaml.Node{Kind: yaml.SequenceNode, Tag: "!!seq"}
		root.Content[i] = seq
		return seq
	}
	if !create {
		return nil
	}
	seq := &yaml.Node{Kind: yaml.SequenceNode, Tag: "!!seq"}
	root.Content = append(root.Content, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: "variables"}, seq)
	return seq
}

func findVariable(seq *yaml.Node, name string) (*yaml.Node, int) {
	if seq == nil {
		return nil, -1
	}
	for i, n := range seq.Content {
		if n.Kind != yaml.MappingNode {
			continue
		}
		if at := configfs.MapIndex(n, "name"); at >= 0 && n.Content[at].Value == name {
			return n, i
		}
	}
	return nil, -1
}

func setValue(m *yaml.Node, key string, v any) error {
	node, err := configfs.ValueNode(v)
	if err != nil {
		return err
	}
	configfs.SetKey(m, key, node)
	return nil
}

func scalarOf(m *yaml.Node, key string) string {
	if i := configfs.MapIndex(m, key); i >= 0 {
		return m.Content[i].Value
	}
	return ""
}

func (p *VariablePlan) newSecretName(stem, variable string) string {
	name := FreeName(SecretName(stem, variable), func(c string) bool { return p.taken[c] })
	p.taken[name] = true
	return name
}

func (p *VariablePlan) put(name, value string) {
	p.puts = append(p.puts, secretPut{name: name, value: value})
}

func invalidEdit(format string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrEditInvalid, fmt.Sprintf(format, args...))
}

func (p *VariablePlan) applyOne(root *yaml.Node, stem string, e VariableEdit) error {
	if e.Name == "" {
		return invalidEdit("name is required")
	}
	create := e.Op == OpSet
	seq := variablesSeq(root, create)
	v, at := findVariable(seq, e.Name)
	if v == nil && e.Op != OpSet {
		return fmt.Errorf("%w: %s", ErrVariableGone, e.Name)
	}
	switch e.Op {
	case OpSet:
		return p.opSet(seq, v, stem, e)
	case OpUnset:
		if ref := SecretNameOf(scalarOf(v, "secret")); ref != "" {
			p.release = append(p.release, ref)
		}
		seq.Content = append(seq.Content[:at], seq.Content[at+1:]...)
	case OpRename:
		if e.NewName == "" {
			return invalidEdit("newName is required")
		}
		SetScalar(v, "name", e.NewName)
	case OpLock:
		return p.opLock(v, stem, e)
	case OpUnlock:
		return p.opUnlock(v, e)
	case OpDescribe:
		return opDescribe(v, e)
	case OpShare:
		return opShare(v, p.files.Kind(), e)
	case OpMove:
		seq.Content = append(seq.Content[:at], seq.Content[at+1:]...)
		to := len(seq.Content)
		if e.Before != "" {
			if _, i := findVariable(seq, e.Before); i >= 0 {
				to = i
			}
		}
		seq.Content = append(seq.Content[:to], append([]*yaml.Node{v}, seq.Content[to:]...)...)
	default:
		return invalidEdit("op %q", e.Op)
	}
	return nil
}

func (p *VariablePlan) opLock(v *yaml.Node, stem string, e VariableEdit) error {
	if scalarOf(v, "secret") != "" {
		return nil
	}
	val := scalarOf(v, "value")
	name := p.newSecretName(stem, e.Name)
	if val != "" {
		p.put(name, val)
	}
	configfs.RemoveKey(v, "value")
	// A shared secret needs hosts the lock cannot invent; the user shares it again.
	configfs.RemoveKey(v, "agent")
	configfs.RemoveKey(v, "agentHosts")
	return setValue(v, "secret", "${secret:"+name+"}")
}

func (p *VariablePlan) opUnlock(v *yaml.Node, e VariableEdit) error {
	if !e.Confirmed {
		return ErrUnconfirmed
	}
	ref := SecretNameOf(scalarOf(v, "secret"))
	if scalarOf(v, "secret") == "" {
		return nil
	}
	val := ""
	if ref != "" {
		got, err := p.files.Secrets().Reveal(ref)
		if err != nil && !errors.Is(err, configfs.ErrSecretMissing) {
			return err
		}
		val = got
		p.release = append(p.release, ref)
	}
	configfs.RemoveKey(v, "secret")
	// A plain shared value reaches every host; the user shares it again.
	configfs.RemoveKey(v, "agent")
	configfs.RemoveKey(v, "agentHosts")
	if val != "" {
		return setValue(v, "value", val)
	}
	return nil
}

func opDescribe(v *yaml.Node, e VariableEdit) error {
	if e.Description == nil {
		return invalidEdit("description is required")
	}
	if *e.Description == "" {
		configfs.RemoveKey(v, "description")
		return nil
	}
	return setValue(v, "description", *e.Description)
}

func opShare(v *yaml.Node, kind string, e VariableEdit) error {
	if kind != KindEnvironment {
		return invalidEdit("only an environment variable can be shared with agents")
	}
	if e.Agent == nil {
		return invalidEdit("agent is required")
	}
	if !*e.Agent {
		configfs.RemoveKey(v, "agent")
		configfs.RemoveKey(v, "agentHosts")
		return nil
	}
	if err := setValue(v, "agent", true); err != nil {
		return err
	}
	if len(e.AgentHosts) > 0 {
		return setValue(v, "agentHosts", e.AgentHosts)
	}
	if scalarOf(v, "secret") == "" {
		configfs.RemoveKey(v, "agentHosts")
	}
	return nil
}

func (p *VariablePlan) opSetExisting(v *yaml.Node, e VariableEdit) error {
	ref := scalarOf(v, "secret")
	switch {
	case ref != "":
		if e.Value != nil {
			return fmt.Errorf("%w: %s is a secret", ErrVariableKind, e.Name)
		}
		name := SecretNameOf(ref)
		if name == "" {
			return fmt.Errorf("%w: %s has no secret name", ErrVariableKind, e.Name)
		}
		p.put(name, *e.SecretValue)
	default:
		if e.SecretValue != nil {
			return fmt.Errorf("%w: %s is not a secret", ErrVariableKind, e.Name)
		}
		if *e.Value == "" {
			configfs.RemoveKey(v, "value")
			return nil
		}
		return setValue(v, "value", *e.Value)
	}
	return nil
}

func (p *VariablePlan) opSet(seq, v *yaml.Node, stem string, e VariableEdit) error {
	if e.Value != nil && e.SecretValue != nil {
		return invalidEdit("a variable has a value or a secret value, not both")
	}
	if e.SecretValue != nil && (*e.SecretValue == "" || strings.ContainsRune(*e.SecretValue, 0)) {
		return invalidEdit("a secret value is not empty and holds no NUL")
	}
	if e.Value == nil && e.SecretValue == nil {
		empty := ""
		e.Value = &empty
	}
	if v != nil {
		return p.opSetExisting(v, e)
	}
	nv := Variable{Name: e.Name}
	if e.SecretValue != nil {
		name := p.newSecretName(stem, e.Name)
		p.put(name, *e.SecretValue)
		nv.Secret = "${secret:" + name + "}"
	} else {
		nv.Value = *e.Value
	}
	node, err := configfs.ValueNode(nv)
	if err != nil {
		return err
	}
	seq.Style = 0
	seq.Content = append(seq.Content, node)
	return nil
}

// SetScalar sets key of the mapping m to a string value, adding the key when absent.
func SetScalar(m *yaml.Node, key, value string) {
	if i := configfs.MapIndex(m, key); i >= 0 {
		m.Content[i].Value, m.Content[i].Tag, m.Content[i].Style = value, "!!str", 0
		return
	}
	m.Content = append(m.Content, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: key}, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: value})
}

// variableFiles is the edit engine's view of a Store.
type variableFiles struct{ s *Store }

// PlanVariableEdits validates edits to environment files; nothing is written. Every edit's scope
// is KindEnvironment; nil for no edits.
func (s *Store) PlanVariableEdits(edits []VariableEdit) (*VariablePlan, error) {
	return PlanEdits(variableFiles{s}, edits)
}

func (variableFiles) Kind() string { return KindEnvironment }
func (variableFiles) Ext() string  { return FileExt }

func (v variableFiles) Locked(fn func() error) error {
	s := v.s
	s.mu.Lock()
	s.pend = &Changes{}
	err := fn()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return err
}

func (v variableFiles) FileOf(ownerID string) (string, error) { return v.s.fileOf(ownerID) }

func (v variableFiles) Check(file string) error {
	s := v.s
	e, ok := s.folder.Get(file)
	switch {
	case !ok:
		return fmt.Errorf("%w: %s", ErrNotFound, file)
	case e.Problem != nil:
		s.noteProblem(file, problemSig(e.Problem))
		return &BrokenError{File: file, Line: e.Problem.Line}
	}
	return nil
}

func (v variableFiles) Read(file string) ([]byte, string, error) { return v.s.folder.Read(file) }

func (v variableFiles) Decode(file string, out []byte) *configfs.Problem {
	_, p := v.s.dec.file(file, out)
	return p
}

func (v variableFiles) Save(file, baseHash, text string) (string, error) {
	d, err := v.s.saveLocked(file, baseHash, text)
	if err != nil {
		return "", err
	}
	return d.Hash, nil
}

func (v variableFiles) Secrets() *Secrets { return v.s.o.Secrets }

func (v variableFiles) SecretNames() ([]string, map[string]bool, error) { return v.s.secretNames() }

func (v variableFiles) Changed(key OwnerKey) {
	v.s.pend.variables(key.ID)
	v.s.pend.Config = true
}
