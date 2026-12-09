package ade

import (
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

type runVars struct {
	Task, Jira, Repo, Branch, Worktree string
	Outside                            bool
}

// substitute fills {task} {jira} {repo} {branch} {worktree} in one pass, so values are not
// re-expanded.
func substitute(text string, v runVars) string {
	return strings.NewReplacer(
		"{task}", v.Task, "{jira}", v.Jira, "{repo}", v.Repo,
		"{branch}", v.Branch, "{worktree}", v.Worktree,
	).Replace(text)
}

// scriptPlaceholders maps each script placeholder to the env var carrying its value.
type scriptPlaceholder struct {
	token, env string
	get        func(runVars) string
}

var scriptPlaceholders = []scriptPlaceholder{
	{"{task}", "KIRA_VAR_TASK", func(v runVars) string { return v.Task }},
	{"{jira}", "KIRA_VAR_JIRA", func(v runVars) string { return v.Jira }},
	{"{repo}", "KIRA_VAR_REPO", func(v runVars) string { return v.Repo }},
	{"{branch}", "KIRA_VAR_BRANCH", func(v runVars) string { return v.Branch }},
	{"{worktree}", "KIRA_VAR_WORKTREE", func(v runVars) string { return v.Worktree }},
}

// scriptEnvRewrite rewrites each placeholder of a script to a reference to an env var holding the
// value, so the shell never parses it as code. Quote context is tracked only to pick the form:
// a wrong guess changes word splitting, never what executes. A comment is copied through with no
// quote tracking (an apostrophe in it must not flip state). A heredoc body is rewritten to bare
// references when its delimiter is unquoted; a quoted-delimiter body is literal to the shell, so
// its placeholders stay literal text.
func scriptEnvRewrite(text string, v runVars) (string, []string) {
	var out strings.Builder
	const (
		bare = iota
		single
		double
	)
	state := bare
	var heredocs []heredoc
	arith := 0 // open parens of an arithmetic expression, where << is a shift
	for i := 0; i < len(text); {
		if p, ok := placeholderAt(text, i); ok {
			ref := "${" + p.env + "}"
			switch state {
			case bare:
				ref = fmt.Sprintf("%c%s%c", 0x22, ref, 0x22)
			case single:
				ref = fmt.Sprintf("'%c%s%c'", 0x22, ref, 0x22)
			}
			out.WriteString(ref)
			i += len(p.token)
			continue
		}
		c := text[i]
		if state == bare {
			if next, ok := arithSpecial(&out, text, i, &arith); ok {
				i = next
				continue
			}
			if next, ok := bareSpecial(&out, text, i, &heredocs); ok {
				i = next
				continue
			}
		}
		out.WriteByte(c)
		i++
		switch {
		case c == '\\' && state != single && i < len(text):
			out.WriteByte(text[i])
			i++
		case c == '\'' && state != double:
			state = map[int]int{bare: single, single: bare}[state]
		case c == '"' && state != single:
			state = map[int]int{bare: double, double: bare}[state]
		}
	}
	env := make([]string, len(scriptPlaceholders))
	for i, p := range scriptPlaceholders {
		env[i] = p.env + "=" + p.get(v)
	}
	return out.String(), env
}

// arithSpecial copies the parens of an arithmetic expression and the << inside it,
// so a shift is never read as a heredoc. It returns the next index.
func arithSpecial(out *strings.Builder, text string, i int, depth *int) (int, bool) {
	switch c := text[i]; {
	case *depth == 0 && c == '(' && strings.HasPrefix(text[i:], "((") &&
		(i == 0 || strings.ContainsRune("$ \t\n;&|()", rune(text[i-1]))):
		*depth = 2
		out.WriteString("((")
		return i + 2, true
	case *depth > 0 && (c == '(' || c == ')'):
		if c == '(' {
			*depth++
		} else {
			*depth--
		}
		out.WriteByte(c)
		return i + 1, true
	case *depth > 0 && strings.HasPrefix(text[i:], "<<"):
		out.WriteString("<<")
		return i + 2, true
	}
	return i, false
}

// bareSpecial handles a comment, a heredoc operator or the newline that starts pending heredoc
// bodies at text[i] in bare quote state: it copies them to out and returns the next index.
func bareSpecial(out *strings.Builder, text string, i int, heredocs *[]heredoc) (int, bool) {
	switch c := text[i]; {
	case c == '#' && (i == 0 || strings.ContainsRune(" \t\n;&|()", rune(text[i-1]))):
		end := strings.IndexByte(text[i:], '\n')
		if end < 0 {
			end = len(text) - i
		}
		out.WriteString(text[i : i+end])
		return i + end, true
	case c == '<' && strings.HasPrefix(text[i:], "<<") && !strings.HasPrefix(text[i:], "<<<"):
		if h, n := parseHeredoc(text[i:]); n > 0 {
			out.WriteString(text[i : i+n])
			*heredocs = append(*heredocs, h)
			return i + n, true
		}
	case c == '\n' && len(*heredocs) > 0:
		out.WriteByte(c)
		i++
		for _, h := range *heredocs {
			i = copyHeredocBody(out, text, i, h)
		}
		*heredocs = nil
		return i, true
	}
	return i, false
}

func placeholderAt(text string, i int) (scriptPlaceholder, bool) {
	for _, p := range scriptPlaceholders {
		if strings.HasPrefix(text[i:], p.token) {
			return p, true
		}
	}
	return scriptPlaceholders[0], false
}

// heredoc is one pending here-document: its terminator word, whether leading tabs of the
// terminator line are ignored (<<-), and whether the delimiter was quoted (body literal).
type heredoc struct {
	delim  string
	dash   bool
	quoted bool
}

// parseHeredoc reads the operator at the start of s (<<, optional -, optional blanks, then a word
// that may be quoted) and returns it with the byte length consumed; 0 when s is not one.
func parseHeredoc(s string) (heredoc, int) {
	n := 2
	h := heredoc{}
	if n < len(s) && s[n] == '-' {
		h.dash = true
		n++
	}
	for n < len(s) && (s[n] == ' ' || s[n] == '\t') {
		n++
	}
	start := n
	for n < len(s) && !strings.ContainsRune(" \t\n;&|()<>", rune(s[n])) {
		n++
	}
	word := s[start:n]
	// A delimiter starts with a letter, underscore or quote: <<= and <<2 are not heredocs.
	if word == "" || !strings.ContainsRune("_'\"\\", rune(word[0])) && !isLetter(word[0]) {
		return h, 0
	}
	if strings.ContainsAny(word, `'"\\`) {
		h.quoted = true
		word = strings.NewReplacer("'", "", `"`, "", `\`, "").Replace(word)
	}
	h.delim = word
	return h, n
}

func isLetter(b byte) bool { return b|0x20 >= 'a' && b|0x20 <= 'z' }

// copyHeredocBody copies the body that starts at i through its terminator line into out and
// returns the index after it. An unquoted body gets bare env references; a body with no
// terminator runs to the end of the text.
func copyHeredocBody(out *strings.Builder, text string, i int, h heredoc) int {
	for i < len(text) {
		end := strings.IndexByte(text[i:], '\n')
		line := text[i:]
		next := len(text)
		if end >= 0 {
			line = text[i : i+end+1]
			next = i + end + 1
		}
		cmp := strings.TrimSuffix(line, "\n")
		if h.dash {
			cmp = strings.TrimLeft(cmp, "\t")
		}
		if cmp == h.delim {
			out.WriteString(line)
			return next
		}
		for j := 0; j < len(line); {
			if p, ok := placeholderAt(line, j); ok && !h.quoted {
				out.WriteString("${" + p.env + "}")
				j += len(p.token)
				continue
			}
			out.WriteByte(line[j])
			j++
		}
		i = next
	}
	return i
}

type promptInput struct {
	Title, JiraKey, JiraURL string
	Vars                    runVars
	Step, Of                int // 1-based position and step count
	Def                     stepDef
	// Message, when non-empty, replaces the composed prompt (the Run dialog's edited text).
	Message string
	// Extra, when non-empty, is added after the body.
	Extra string
	// Notes are the task's user notes, newest first; Handover and HandoverFrom are what the
	// previous stage left. They stay when Message replaces the header.
	Notes, Handover, HandoverFrom string
	Context                       []string
	// Files is the task-folder fragment; zero without a files root.
	Files llmprompts.FilesVars
}

// stepVars maps a run to the step prompt's template variables; Message and the step prompt arrive
// substituted and trimmed.
func stepVars(in promptInput) llmprompts.StepVars {
	v := llmprompts.StepVars{
		Title: in.Vars.Task, JiraKey: in.JiraKey, JiraURL: in.JiraURL,
		Repo: in.Vars.Repo, Branch: in.Vars.Branch, Worktree: in.Vars.Worktree, Outside: in.Vars.Outside,
		StepNumber: in.Step, StepCount: in.Of, StepName: in.Def.Name,
		StepPrompt: strings.TrimRight(substitute(in.Def.Prompt, in.Vars), "\n"),
		Extra:      in.Extra, Context: in.Context,
		Finish: agentmcp.FinishVars(resultSpecs(in.Def.Results)),
		Notes:  capNotes(in.Notes), Handover: capNotes(in.Handover), HandoverFrom: in.HandoverFrom, Files: in.Files,
	}
	if in.Message != "" {
		v.Message = strings.TrimRight(substitute(in.Message, in.Vars), "\n")
	}
	return v
}

func composePrompt(src llmprompts.Source, in promptInput) string {
	return llmprompts.AdeStepPrompt.Text(src, stepVars(in))
}

// composeResumePrompt is a resumed run's message: the line, the task-files reminder, then the
// finish_step instruction.
func composeResumePrompt(src llmprompts.Source, line string, files llmprompts.FilesVars, results []adewire.StepResult, space bool) string {
	if files.Folder != "" {
		line += "\n" + llmprompts.HeadlessSpaceFiles.Text(src, files)
	}
	finish := agentmcp.FinishInstruction
	if !space { // a review round has no Space grant and finishes with finish_step
		finish = agentmcp.PlainFinishInstruction
	}
	return line + "\n\n" + finish(src, resultSpecs(results)) + "\n"
}

type repoLine struct {
	Nick, Branch, Worktree string
	Base                   string
	ReadOnlyRoot           string
	BranchID               string
	ChangeRequestURL       string
}

func repoLineVars(repos []repoLine) []llmprompts.RepoLineVars {
	out := make([]llmprompts.RepoLineVars, len(repos))
	for i, r := range repos {
		out[i] = llmprompts.RepoLineVars{Repo: r.Nick, Branch: r.Branch, Worktree: r.Worktree, Base: r.Base, ReadOnlyRoot: r.ReadOnlyRoot, ChangeRequestURL: r.ChangeRequestURL}
	}
	return out
}

// composeManualMessage is the first message of a manual step's session; the step prompt sees every
// writable repo.
func composeManualMessage(src llmprompts.Source, step adewire.WorkflowStep, title, jiraKey, jiraURL, notes string, repos []repoLine, folder string, in handoverText, files llmprompts.FilesVars) string {
	v := llmprompts.ManualVars{
		StepName: step.Name, Title: title, JiraKey: jiraKey, JiraURL: jiraURL,
		Notes: capNotes(notes), Repos: repoLineVars(repos), Folder: folder, Outside: step.OutsideRepo, Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	}
	if step.Prompt != "" {
		v.StepPrompt = substitute(step.Prompt, repoVars(title, jiraKey, repos))
	}
	return llmprompts.AdeManualMessage.Text(src, v)
}

func repoVars(title, jiraKey string, repos []repoLine) runVars {
	vars := runVars{Task: title, Jira: jiraKey}
	var nicks, names, trees []string
	for _, r := range repos {
		if r.ReadOnlyRoot == "" {
			nicks, names, trees = append(nicks, r.Nick), append(names, r.Branch), append(trees, r.Worktree)
		}
	}
	vars.Repo, vars.Branch, vars.Worktree = strings.Join(nicks, ", "), strings.Join(names, ", "), strings.Join(trees, ", ")
	return vars
}

const reviewNotesMax = 2000

func capNotes(notes string) string {
	if r := []rune(notes); len(r) > reviewNotesMax {
		return string(r[:reviewNotesMax])
	}
	return notes
}

func composeReviewMessage(src llmprompts.Source, title, jiraKey, jiraURL, notes string, repos []repoLine, in handoverText, files llmprompts.FilesVars) string {
	return llmprompts.AdeReviewMessage.Text(src, llmprompts.ReviewVars{
		Title: title, JiraKey: jiraKey, JiraURL: jiraURL, Notes: capNotes(notes), Repos: repoLineVars(repos),
		Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	})
}

// composeStartMessage is the first message of a branch-level Start session; step is "" when the
// workflow has none.
func composeStartMessage(src llmprompts.Source, title, jiraKey, jiraURL string, repo repoLine, step string, context []string, in handoverText, files llmprompts.FilesVars) string {
	return llmprompts.AdeStartMessage.Text(src, llmprompts.StartVars{
		Title: title, JiraKey: jiraKey, JiraURL: jiraURL,
		Repo: repo.Nick, Branch: repo.Branch, Worktree: repo.Worktree, ReadOnlyRoot: repo.ReadOnlyRoot,
		StepName: step, Context: context, Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	})
}
