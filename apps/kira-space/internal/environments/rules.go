package environments

import (
	_ "embed"
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apiaccess"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/palette"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

//go:embed schema/environment.schema.json
var environmentSchema []byte

const (
	ruleVarUnique = "Variable names are unique in the file."
	ruleVarKind   = "A variable has a value or a secret, not both."
	ruleAgent     = "agentHosts is set only on a secret variable with agent: true, and that secret lists at least one allowed host. Each host is host, host:port or *.domain, with an optional http:// prefix."
	ruleStem      = "The file name without .environment.yaml is the environment id: lowercase letters, digits and -, starting with a letter or digit, up to 64 characters. A file with another name is listed but not used."
)

// Problem is a file problem at path with the catalog message key.
func Problem(path, key string, vars map[string]string) *configfs.Problem {
	return &configfs.Problem{Path: path, Message: i18n.T(key, vars)}
}

// VarUniqueRule refuses a repeated variable name; vars picks the variables of one file kind.
func VarUniqueRule[T any](vars func(T) []Variable) configfs.Rule[T] {
	return configfs.Rule[T]{Doc: ruleVarUnique, Check: func(f T, _ configfs.Locator) *configfs.Problem {
		seen := map[string]bool{}
		for i, v := range vars(f) {
			if seen[v.Name] {
				return Problem(fmt.Sprintf("/variables/%d/name", i), "backend.studio.apiFiles.variableDuplicate.body", map[string]string{"name": v.Name})
			}
			seen[v.Name] = true
		}
		return nil
	}}
}

// VarKindRule refuses a variable holding both a value and a secret.
func VarKindRule[T any](vars func(T) []Variable) configfs.Rule[T] {
	return configfs.Rule[T]{Doc: ruleVarKind, Check: func(f T, _ configfs.Locator) *configfs.Problem {
		for i, v := range vars(f) {
			if v.Value != "" && v.Secret != "" {
				return Problem(fmt.Sprintf("/variables/%d/secret", i), "backend.studio.apiFiles.variableBoth.body", map[string]string{"name": v.Name})
			}
		}
		return nil
	}}
}

func agentRule() configfs.Rule[File] {
	return configfs.Rule[File]{Doc: ruleAgent, Check: func(f File, _ configfs.Locator) *configfs.Problem {
		for i, v := range f.Variables {
			if p := agentProblem(i, v); p != nil {
				return p
			}
		}
		return nil
	}}
}

func agentProblem(i int, v Variable) *configfs.Problem {
	at := fmt.Sprintf("/variables/%d/agentHosts", i)
	vars := map[string]string{"name": v.Name}
	switch {
	case len(v.AgentHosts) > 0 && (!v.Agent || v.Secret == ""):
		return Problem(at, "backend.studio.apiFiles.agentHostsMisplaced.body", vars)
	case v.Agent && v.Secret != "" && len(v.AgentHosts) == 0:
		return Problem(fmt.Sprintf("/variables/%d/agent", i), "backend.studio.apiFiles.agentHostsRequired.body", vars)
	}
	for j, h := range v.AgentHosts {
		if _, err := apiaccess.ParseHostRule(h); err != nil {
			return Problem(fmt.Sprintf("%s/%d", at, j), "backend.studio.apiFiles.agentHostInvalid.body", map[string]string{"name": v.Name, "host": h})
		}
	}
	return nil
}

func fileVars(f File) []Variable { return f.Variables }

type decoders struct {
	file configfs.DecodeFunc[File]
	doc  configfs.DocModel
}

func newDecoders() (decoders, error) {
	schema, err := assembleSchema()
	if err != nil {
		return decoders{}, err
	}
	decode, doc, err := configfs.YAMLSchema[File](schema, VarUniqueRule(fileVars), VarKindRule(fileVars), agentRule())
	if err != nil {
		return decoders{}, err
	}
	doc.Rules = append(doc.Rules, ruleStem)
	return decoders{file: withStem(decode), doc: doc}, nil
}

// withStem refuses a file whose name is not a valid id, before the content is read.
func withStem(decode configfs.DecodeFunc[File]) configfs.DecodeFunc[File] {
	return func(file string, src []byte) (File, *configfs.Problem) {
		if _, ok := StemOf(file, FileExt); !ok {
			return File{}, &configfs.Problem{Message: i18n.T("backend.studio.apiFiles.fileName.body", nil)}
		}
		return decode(file, src)
	}
}

// assembleSchema writes the palette into the schema, so they cannot drift.
func assembleSchema() ([]byte, error) {
	var root map[string]any
	if err := json.Unmarshal(environmentSchema, &root); err != nil {
		return nil, fmt.Errorf("environments: schema: %w", err)
	}
	names := palette.Names()
	enum := make([]any, len(names))
	for i, n := range names {
		enum[i] = n
	}
	root["properties"].(map[string]any)["color"].(map[string]any)["enum"] = enum
	return json.Marshal(root)
}
