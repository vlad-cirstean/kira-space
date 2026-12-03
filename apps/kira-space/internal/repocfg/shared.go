package repocfg

import (
	"encoding/json"
	"fmt"
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/gitremote"
)

// MaxOriginBytes bounds the origin of a shared file.
const MaxOriginBytes = 2048

// SharedFile is a repo file as a shared config repository carries it: named by origin URL, safe
// keys only.
type SharedFile struct {
	Origin              string            `json:"origin"`
	IntegrationBranches []string          `json:"integration_branches,omitempty"`
	Environments        []Environment     `json:"environments,omitempty"`
	Services            []model.ScriptRef `json:"services,omitempty"`
	Worktree            *SharedWorktree   `json:"worktree,omitempty"`
	Review              *Review           `json:"review,omitempty"`
}

// SharedWorktree holds the worktree leaves a shared file may set; base_path stays local.
type SharedWorktree struct {
	PrepareScript  *string          `json:"prepare_script,omitempty"`
	PrepareRun     *model.ScriptRef `json:"prepare_run,omitempty"`
	PrepareTimeout *string          `json:"prepare_timeout,omitempty"`
}

// file is a File of the shared leaves, so repo rules run unchanged.
func (sf SharedFile) file() File {
	f := File{IntegrationBranches: sf.IntegrationBranches, Environments: sf.Environments, Services: sf.Services, Review: sf.Review}
	if w := sf.Worktree; w != nil {
		f.Worktree = &Worktree{PrepareScript: w.PrepareScript, PrepareRun: w.PrepareRun, PrepareTimeout: w.PrepareTimeout}
	}
	return f
}

func sharedOf(origin string, f File) SharedFile {
	sf := SharedFile{Origin: origin, IntegrationBranches: f.IntegrationBranches, Environments: f.Environments, Services: f.Services, Review: f.Review}
	if w := f.Worktree; w != nil && (w.PrepareScript != nil || w.PrepareRun != nil || w.PrepareTimeout != nil) {
		sf.Worktree = &SharedWorktree{PrepareScript: w.PrepareScript, PrepareRun: w.PrepareRun, PrepareTimeout: w.PrepareTimeout}
	}
	return sf
}

var sharedDropped = []string{"path", "nickname", "graph", "stash", "pull", "git_host", "checkout"}

// assembleSharedSchema derives the shared schema from the repo schema, so limits cannot drift:
// drops local-only keys, requires origin.
func assembleSharedSchema(hosts []string) ([]byte, error) {
	raw, err := assembleSchema(hosts)
	if err != nil {
		return nil, err
	}
	var root map[string]any
	if err := json.Unmarshal(raw, &root); err != nil {
		return nil, fmt.Errorf("repocfg: shared schema: %w", err)
	}
	props := root["properties"].(map[string]any)
	for _, k := range sharedDropped {
		delete(props, k)
	}
	delete(props["worktree"].(map[string]any)["properties"].(map[string]any), "base_path")
	props["origin"] = map[string]any{
		"type":        "string",
		"minLength":   1,
		"maxLength":   MaxOriginBytes,
		"description": "The repository this file configures, by the URL of its origin remote. Every registered repository whose origin remote is this URL gets the keys below. The URL is compared without scheme, user, port and .git suffix, so https and ssh spellings match.",
	}
	root["required"] = []string{"origin"}
	root["description"] = "A shared repo settings file: the keys a team may share, bound to repositories by origin."
	return json.Marshal(root)
}

func originRule() configfs.Rule[SharedFile] {
	return configfs.Rule[SharedFile]{
		Doc: "`origin` is a remote URL with a host and a path and no password.",
		Check: func(sf SharedFile, _ configfs.Locator) *configfs.Problem {
			if _, ok := gitremote.Key(sf.Origin); !ok || originHasPassword(sf.Origin) {
				return problem("/origin", "backend.space.repoFiles.originInvalid.body")
			}
			return nil
		},
	}
}

func originHasPassword(raw string) bool {
	if !strings.Contains(raw, "://") {
		return false
	}
	u, err := url.Parse(strings.TrimSpace(raw))
	if err != nil || u.User == nil {
		return false
	}
	_, has := u.User.Password()
	return has
}

// sharedRules are the repo rules for shared keys, plus the origin check.
func sharedRules() []configfs.Rule[SharedFile] {
	rules := []configfs.Rule[File]{integrationBranchesRule(), environmentsRule(), prepareExclusiveRule(), scriptRefsRule(), servicesRule(), prepareTimeoutRule()}
	out := make([]configfs.Rule[SharedFile], 0, len(rules)+1)
	out = append(out, originRule())
	for _, r := range rules {
		out = append(out, configfs.Rule[SharedFile]{
			Doc:   r.Doc,
			Check: func(sf SharedFile, at configfs.Locator) *configfs.Problem { return r.Check(sf.file(), at) },
		})
	}
	return out
}

// CheckShared is a shared file's first problem, or "" when clean.
func (s *Store) CheckShared(data []byte) string {
	if _, p := s.shared("", data); p != nil {
		return p.Message
	}
	return ""
}

// CheckLocal is data's first problem as the repo file named file, or "" when clean.
func (s *Store) CheckLocal(file string, data []byte) string {
	if _, p := s.folder.Decode(file, data); p != nil {
		return p.Message
	}
	return ""
}

// NewFile returns the name and starting text for a repo without a file; taken lists names an
// earlier new file claimed.
func (s *Store) NewFile(repoID string, taken map[string]bool) (string, []byte, error) {
	id := Key(repoID)
	name, err := s.freeName(slug(id), taken)
	if err != nil {
		return "", nil, err
	}
	text, err := configfs.RenderYAML(File{Path: id}, header)
	if err != nil {
		return "", nil, err
	}
	return name, text, nil
}

// SharedText is a repo's shared file under origin: origin plus shared keys, never local ones.
func (s *Store) SharedText(repoID, origin string) ([]byte, error) {
	var f File
	if file := s.FileFor(repoID); file != "" {
		if v, ok := s.Value(file); ok {
			f = v
		}
	}
	return configfs.RenderYAML(sharedOf(origin, f), "Shared Kira repo settings: applies to every repository with this origin.")
}
