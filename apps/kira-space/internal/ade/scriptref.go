package ade

import (
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// scriptUse says who references a Run script: its kind and file.
type scriptUse struct{ kind, file string }

var (
	workflowUse = scriptUse{scripts.KindSmart, "workflow file"}
	repoFileUse = scriptUse{scripts.KindScript, "repo file"}
)

// resolvedScript is a referenced Run script with params, env and folder resolved.
type resolvedScript struct {
	script   scripts.CustomScript
	env      []string
	rendered map[string]string
	secrets  []string
	dir      string
}

// refReason is why a reference cannot resolve.
type refReason string

func (r refReason) Error() string { return string(r) }

func refFail(format string, a ...any) error { return refReason(fmt.Sprintf(format, a...)) }

// resolveScriptRef finds the one script of use.kind named name and resolves its params, env and
// folder as a workflow step does.
func (b *TaskBoard) resolveScriptRef(all []scripts.CustomScript, use scriptUse, name string, given map[string][]string, vars map[string]string, adeDir string) (*resolvedScript, error) {
	if b.deps.CustomScripts == nil {
		return nil, refFail("scripts are not available")
	}
	script, err := findRefScript(all, use, name)
	if err != nil {
		return nil, err
	}
	params, err := b.secretParams(script, given, use.file)
	if err != nil {
		var r refReason
		if errors.As(err, &r) {
			return nil, r
		}
		return nil, refFail("%s", err)
	}
	vals, missing, err := scripts.ParamValues(script.Params, params)
	if err != nil {
		return nil, refFail("%s", err)
	}
	if len(missing) > 0 {
		return nil, refFail("needs a value for %s", strings.Join(missing, ", "))
	}
	rendered := maps.Clone(vars)
	res := &resolvedScript{script: script, dir: adeDir}
	env, err := b.referenceEnv(script, res)
	if err != nil {
		return nil, err
	}
	for _, v := range scripts.BuiltinVars {
		env = append(env, scripts.BuiltinEnv(v)+"="+rendered[v])
	}
	for _, v := range vals {
		env = append(env, scripts.EnvName(v.Name)+"="+v.Env)
		if v.Secret {
			res.secrets = append(res.secrets, v.Env)
		} else {
			rendered[v.Name] = v.Rendered
		}
	}
	res.env, res.rendered = env, rendered
	if !script.UseAdeDir {
		dir := scripts.ResolveDir(script, b.deps.ScriptsHome)
		if err := scripts.PrepareDir(dir); err != nil {
			return nil, refFail("%s", err)
		}
		res.dir = dir.Path
	}
	return res, nil
}

// referenceEnv exports the variables of the script's own environment binding, ahead of the
// built-ins and params so those win. A normal script gets secrets, which join res.secrets for
// masking; a smart script gets plain values only. An unresolved binding fails the reference.
func (b *TaskBoard) referenceEnv(script scripts.CustomScript, res *resolvedScript) ([]string, error) {
	env := []string{}
	if b.deps.Environment == nil || script.Environment == "" || script.Environment == scripts.EnvOff {
		return env, nil
	}
	re, err := b.deps.Environment(script.Environment, script.Kind != scripts.KindSmart)
	if err != nil {
		var ie *ipcerr.Error
		if errors.As(err, &ie) && ie.Message != "" {
			return nil, refFail("environment: %s", ie.Message)
		}
		return nil, refFail("environment: %s", err)
	}
	for _, v := range re.Vars {
		env = append(env, v.Name+"="+v.Value)
		if v.Secret {
			res.secrets = append(res.secrets, v.Value)
		}
	}
	return env, nil
}

// findRefScript finds the one script of use.kind named name; a problem is a refReason.
func findRefScript(all []scripts.CustomScript, use scriptUse, name string) (scripts.CustomScript, error) {
	var found []scripts.CustomScript
	otherKind := false
	for _, s := range all {
		if s.Name != name {
			continue
		}
		if s.Kind == use.kind && (use.kind != scripts.KindSmart || s.Smart != nil) {
			found = append(found, s)
		} else {
			otherKind = true
		}
	}
	switch len(found) {
	case 0:
		if otherKind && use.kind == scripts.KindScript {
			return scripts.CustomScript{}, refFail("is a smart script: a %s runs a normal script", use.file)
		}
		return scripts.CustomScript{}, refFail("not found")
	case 1:
		return found[0], nil
	default:
		return scripts.CustomScript{}, refFail("%d scripts have that name", len(found))
	}
}

func (b *TaskBoard) listScripts() ([]scripts.CustomScript, error) {
	if b.deps.CustomScripts == nil {
		return nil, nil
	}
	return b.deps.CustomScripts.List()
}

// secretParams is the step's param values with saved secrets filled from the sealed value; a
// workflow file never carries a secret.
func (b *TaskBoard) secretParams(script scripts.CustomScript, given map[string][]string, file string) (map[string][]string, error) {
	out := make(map[string][]string, len(given))
	maps.Copy(out, given)
	for _, p := range script.Params {
		if p.Secret && len(given[p.Name]) == 0 {
			delete(out, p.Name)
		}
	}
	var want []string
	for _, p := range script.Params {
		if !p.Secret {
			continue
		}
		if len(given[p.Name]) > 0 {
			return nil, fmt.Errorf("%s is a secret param: save its value in the script, not in the %s", p.Name, file)
		}
		if slices.Contains(script.SavedSecrets, p.Name) {
			want = append(want, p.Name)
		}
	}
	if len(want) == 0 {
		return out, nil
	}
	vals, unreadable, err := b.deps.CustomScripts.SecretValues(script.ID)
	if err != nil {
		return nil, err
	}
	for _, n := range want {
		if v, ok := vals[n]; ok {
			out[n] = []string{v}
		} else if e, bad := unreadable[n]; bad {
			return nil, fmt.Errorf("the saved value of %s cannot be read, set it again in the script: %w", n, e)
		}
	}
	return out, nil
}
