package agentmcp

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"net/url"
	"slices"
	"strings"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// Artifact limits, shared by the tool, the engine and the bridge.
const (
	MaxArtifactsPerCall = 20
	MaxArtifactsPerTask = 200
	MaxArtifactTitle    = 200
	MaxArtifactURL      = 2048
	MaxArtifactRef      = 512
	// maxArtifactsReply caps the artifacts a finishing reply lists.
	maxArtifactsReply = 100
	// artifactsReplyTimeout bounds the listing a finishing reply waits for.
	artifactsReplyTimeout = 10 * time.Second
)

// Artifact kinds an agent or the user may report; detected kinds (branch) are never reported.
const (
	ArtifactChangeRequest = "changeRequest"
	ArtifactIssue         = "issue"
	ArtifactDeployment    = "deployment"
	ArtifactDoc           = "doc"
	ArtifactLink          = "link"
)

// ReportableKinds lists the kinds an agent may report, in the order messages show them.
func ReportableKinds() []string {
	return []string{ArtifactChangeRequest, ArtifactIssue, ArtifactDeployment, ArtifactDoc, ArtifactLink}
}

func kindsText() string {
	k := ReportableKinds()
	return strings.Join(k[:len(k)-1], ", ") + " or " + k[len(k)-1]
}

func ReportableArtifactKind(kind string) bool {
	return slices.Contains(ReportableKinds(), kind)
}

// ArtifactInput is one reported artifact: a url (http or https) or a ref (file path, name), plus a
// title.
type ArtifactInput struct {
	Kind  string `json:"kind"`
	Title string `json:"title,omitempty"`
	URL   string `json:"url,omitempty"`
	Ref   string `json:"ref,omitempty"`
}

type Artifact struct {
	Kind   string `json:"kind"`
	Title  string `json:"title"`
	URL    string `json:"url,omitempty"`
	Ref    string `json:"ref,omitempty"`
	Status string `json:"status,omitempty"`
	Repo   string `json:"repo,omitempty"`
	Source string `json:"source"`
}

type ArtifactGap struct {
	Source string `json:"source"`
	Repo   string `json:"repo,omitempty"`
}

// TaskArtifacts is a task's artifacts; Gaps lists failed sources, so the list is partial.
type TaskArtifacts struct {
	Artifacts []Artifact    `json:"artifacts"`
	Gaps      []ArtifactGap `json:"gaps"`
}

// CleanArtifact trims an input and returns it, or the refusal text when it breaks a rule.
func CleanArtifact(in ArtifactInput) (ArtifactInput, string) {
	return CleanArtifactAs(in, ReportableArtifactKind)
}

func CleanArtifactAs(in ArtifactInput, kindOK func(string) bool) (ArtifactInput, string) {
	in.Kind, in.Title = strings.TrimSpace(in.Kind), strings.TrimSpace(in.Title)
	in.URL, in.Ref = strings.TrimSpace(in.URL), strings.TrimSpace(in.Ref)
	switch {
	case !kindOK(in.Kind):
		return in, fmt.Sprintf("unknown kind %q; use %s.", in.Kind, kindsText())
	case in.Title == "":
		return in, "title must not be empty."
	case len(in.Title) > MaxArtifactTitle:
		return in, fmt.Sprintf("title is too long: at most %d bytes.", MaxArtifactTitle)
	case in.URL == "" && in.Ref == "":
		return in, "give a url or a ref."
	case len(in.URL) > MaxArtifactURL:
		return in, fmt.Sprintf("url is too long: at most %d bytes.", MaxArtifactURL)
	case len(in.Ref) > MaxArtifactRef:
		return in, fmt.Sprintf("ref is too long: at most %d bytes.", MaxArtifactRef)
	}
	if in.URL != "" {
		u, err := url.Parse(in.URL)
		if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
			return in, "url must be an absolute http or https address."
		}
		in.URL = normalizeArtifactURL(u)
	}
	return in, ""
}

// NormalizeArtifactURL is the stored form of a link URL; text that does not parse as one is only
// trimmed.
func NormalizeArtifactURL(raw string) string {
	raw = strings.TrimSpace(raw)
	u, err := url.Parse(raw)
	if err != nil {
		return strings.TrimRight(raw, "/")
	}
	return normalizeArtifactURL(u)
}

// normalizeArtifactURL is the dedupe form: lower-case scheme and host, no fragment or trailing
// slash, query kept.
func normalizeArtifactURL(u *url.URL) string {
	n := *u
	n.Scheme, n.Host = strings.ToLower(n.Scheme), strings.ToLower(n.Host)
	n.Fragment, n.RawFragment = "", ""
	n.Path = strings.TrimRight(n.Path, "/")
	n.RawPath = strings.TrimRight(n.RawPath, "/")
	return n.String()
}

// artifactsReply is the compact-JSON artifacts block a finishing call appends; failure becomes a
// one-line note, never fails the finish.
func (s *Server) artifactsReply(ctx context.Context, req *mcp.CallToolRequest, taskID string) mcp.Content {
	ctx, done := s.callCtx(ctx, req)
	defer done()
	ctx, cancel := context.WithTimeout(ctx, artifactsReplyTimeout)
	defer cancel()
	list, err := s.space.ListArtifacts(ctx, taskID)
	if err != nil {
		slog.Warn("agentmcp: list artifacts", "scope", "ade", "task", taskID, "err", err)
		return &mcp.TextContent{Text: llmprompts.HeadlessArtifactsUnavailable.Text(s.prompts, llmprompts.NoVars{})}
	}
	more := 0
	if n := len(list.Artifacts); n > maxArtifactsReply {
		more, list.Artifacts = n-maxArtifactsReply, list.Artifacts[:maxArtifactsReply]
	}
	if list.Artifacts == nil {
		list.Artifacts = []Artifact{}
	}
	if list.Gaps == nil {
		list.Gaps = []ArtifactGap{}
	}
	body, err := json.Marshal(list)
	if err != nil {
		slog.Warn("agentmcp: encode artifacts", "scope", "ade", "task", taskID, "err", err)
		return &mcp.TextContent{Text: llmprompts.HeadlessArtifactsUnavailable.Text(s.prompts, llmprompts.NoVars{})}
	}
	text := llmprompts.HeadlessArtifactsHeader.Text(s.prompts, llmprompts.NoVars{}) + "\n" + string(body)
	if more > 0 {
		text += "\n" + llmprompts.HeadlessArtifactsMore.Text(s.prompts, llmprompts.CountVars{Count: more})
	}
	return &mcp.TextContent{Text: text}
}

// artifactBlocks is the task's artifacts block for a Kira Space task grant with Space tools wired.
func (s *Server) artifactBlocks(ctx context.Context, req *mcp.CallToolRequest, g Grant) []mcp.Content {
	if g.Space && g.TaskID != "" && s.space != nil {
		return []mcp.Content{s.artifactsReply(ctx, req, g.TaskID)}
	}
	return nil
}

func (s *Server) finishContent(ctx context.Context, req *mcp.CallToolRequest, ack string, g Grant) []mcp.Content {
	return append([]mcp.Content{&mcp.TextContent{Text: ack}}, s.artifactBlocks(ctx, req, g)...)
}
