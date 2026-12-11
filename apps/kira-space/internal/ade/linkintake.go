package ade

import (
	"context"
	"fmt"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Link intake reads pasted text as one tracker link: a code host issue or change request, or Jira.
// The hotkey popup, the capture box and New task all go through it.

// IntakeClass is pasted text read as one tracker link: the popup kind and badge.
type IntakeClass struct {
	// Kind is githost.LinkChangeRequest or githost.LinkIssue.
	Kind  string
	Label string
	// Title is the title given in the text beside the link, else "".
	Title string
}

type linkIntake struct {
	class    linkClass
	kind     string
	label    string
	title    string // given in the text
	fallback string // owner/name#n or the Jira key
	jira     *adewire.Jira
	hostURL  string // canonical host link, "" for Jira
}

// normalizeLink is the registry's link normaliser, trim-only without a registry.
func (b *TaskBoard) normalizeLink(s string) string {
	if reg := b.hostRegistry(); reg != nil {
		return reg.NormalizeLink(s)
	}
	return strings.TrimSpace(s)
}

// ClassifyIntake reads text as one tracker link without calling a host API; false for plain text,
// a non-tracker link or several links.
func (b *TaskBoard) ClassifyIntake(ctx context.Context, text string) (IntakeClass, bool) {
	in, ok, err := b.readIntake(ctx, text)
	if err != nil || !ok {
		return IntakeClass{}, false
	}
	return IntakeClass{Kind: in.kind, Label: in.label, Title: in.title}, true
}

// ReadLinkText names what a search field holds, offline: a tracker link as ClassifyIntake reads
// it (Jira as "jira"), else a code host tree link as "branch", else Kind "".
func (b *TaskBoard) ReadLinkText(ctx context.Context, text string) adewire.LinkReading {
	if in, ok, err := b.readIntake(ctx, text); err == nil && ok {
		kind := in.kind
		if in.jira != nil {
			kind = "jira"
		}
		return adewire.LinkReading{Kind: kind, Label: in.label}
	}
	reg := b.hostRegistry()
	if reg == nil {
		return adewire.LinkReading{}
	}
	if _, _, link, ok := reg.ParseBranchLink(ctx, b.normalizeLink(text)); ok && !link.Issue {
		return adewire.LinkReading{Kind: "branch", Label: link.Repo.Owner + "/" + link.Repo.Name + " " + link.TreePath}
	}
	return adewire.LinkReading{}
}

// readIntake is the offline half; the error is a refusal worded for the owner (several links).
func (b *TaskBoard) readIntake(ctx context.Context, text string) (linkIntake, bool, error) {
	p, code := parseLinkText(text, b.normalizeLink)
	if code != "" {
		return linkIntake{}, false, linkRefusal(code)
	}
	if p.URL == "" {
		ref, ok := ParseJiraRef(p.Words)
		if !ok {
			return linkIntake{}, false, nil
		}
		return jiraIntake(ref, ""), true, nil
	}
	c, code := b.classifyLink(ctx, model.AdeTask{}, p)
	if code != "" {
		return linkIntake{}, false, nil
	}
	switch c.Origin {
	case linkOriginJira:
		ref, _ := ParseJiraRef(p.URL)
		in := jiraIntake(ref, p.Title)
		in.class = c
		return in, true, nil
	case linkOriginHost:
		return b.hostIntake(ctx, c, p.Title), true, nil
	}
	return linkIntake{}, false, nil
}

func jiraIntake(ref JiraRef, title string) linkIntake {
	return linkIntake{
		class: linkClass{Origin: linkOriginJira, Ref: ref.Key}, kind: githost.LinkIssue,
		label: "Jira " + ref.Key, title: title, fallback: ref.Key, jira: &adewire.Jira{Key: ref.Key, URL: ref.URL},
	}
}

func (b *TaskBoard) hostIntake(ctx context.Context, c linkClass, title string) linkIntake {
	in := linkIntake{class: c, kind: c.Kind, label: "Issue " + c.Ref, title: title, fallback: c.Ref, hostURL: c.URL}
	reg := b.hostRegistry()
	if c.Kind == githost.LinkChangeRequest {
		in.label = "Change request " + c.Ref
		if prov, repo, n, ok := reg.ParseChangeRequestLink(ctx, c.URL); ok {
			name := repo.Owner + "/" + repo.Name
			in.label = prov.Terms().ChangeRequestShort + " #" + strconv.Itoa(n) + " " + name
			in.fallback, in.hostURL = name+"#"+strconv.Itoa(n), prov.ChangeRequestURL(repo, n)
		}
		return in
	}
	if _, _, bl, ok := reg.ParseBranchLink(ctx, c.URL); ok && bl.Issue && bl.Number > 0 {
		n, name := strconv.Itoa(bl.Number), bl.Repo.Owner+"/"+bl.Repo.Name
		in.label, in.fallback = "Issue #"+n+" "+name, name+"#"+n
		in.hostURL = fmt.Sprintf("https://%s/%s/%s/issues/%s", bl.Repo.Host, bl.Repo.Owner, bl.Repo.Name, n)
	}
	return in
}

// resolveIntake is readIntake plus the host's own title and kind for a code host link: an issue
// link that is a pull request, as a short reference may be, becomes that. A failed host call keeps
// the offline reading.
func (b *TaskBoard) resolveIntake(ctx context.Context, text string) (linkIntake, bool, error) {
	in, ok, err := b.readIntake(ctx, text)
	if err != nil || !ok || in.hostURL == "" {
		return in, ok, err
	}
	d, found := b.hostRegistry().LinkDetail(ctx, in.hostURL)
	if !found {
		return in, true, nil
	}
	if d.URL != "" && !sameLinkURL(d.URL, in.hostURL) {
		if re, rok, rerr := b.readIntake(ctx, d.URL); rerr == nil && rok && re.hostURL != "" {
			re.title = in.title
			in = re
		}
	}
	if in.title == "" {
		in.title = strings.TrimSpace(d.Title)
	}
	return in, true, nil
}

// taskTitle is the title the task takes: given, host's, then the fallback.
func (in linkIntake) taskTitle() string {
	if in.title != "" {
		return clipTaskName(in.title)
	}
	return clipTaskName(in.fallback)
}

// clipTaskName trims a host-derived title to the task title limit at a rune boundary: the user
// typed only the link, so a long host title must not refuse it.
func clipTaskName(t string) string {
	if len(t) > adewire.MaxTaskNameBytes {
		t = strings.ToValidUTF8(t[:adewire.MaxTaskNameBytes], "")
	}
	return t
}
