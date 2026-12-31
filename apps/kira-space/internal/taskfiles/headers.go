package taskfiles

// Header texts: a Kira-created content file starts with one comment line (YAML `#`, Markdown `<!--
// `); notes and handovers carry none.
// LinkEntryExample is one links.yaml entry's shape, for the header and for errors.
const LinkEntryExample = "- {kind: changeRequest|issue|deployment|doc|link, title: <text>, url: https://...}"

const (
	headerLinks = "Kira links. Entry: " + LinkEntryExample + ". Kira applies edits on save."
	headerProof = "Kira proof. Kira applies edits on save."
	headerState = "Read-only. Kira rewrites this file. State changes: call state. status is done, pending (the user must answer), waiting (Kira or a queue is on it), denied or failed (see note). repos[].prepare: ready means run code there; none, call state worktree.prepare; running, wait; failed or approval, read note. repos[] also shows the pull request, CI, conflicts with its base, integration, deployments and services; a missing entry means nothing to report. Kira rewrites the file when one changes; pr.checkedAt is the host answer at the last write. gh pr checks names failed checks. Your text goes in notes/<name>.md."
	headerTask  = "Read-only. Kira rewrites this file. State changes: call state. Your text goes in notes/<name>.md or your handover draft."
)

// RestoreText is what an agent reads when Kira restored a Kira-owned file it edited: where its text
// goes instead.
func RestoreText(rel string, k Kind) string {
	switch k {
	case KindState:
		return "state.yaml is Kira's; Kira restored it. Change task state with the state tool (fix field shows the call); write notes in notes/<name>.md."
	case KindTask:
		return "task.yaml is the user's; Kira restored it. Put your text in notes/<name>.md or your handover draft."
	case KindReadme:
		return "README.md is Kira's; Kira restored it. Put your text in notes/<name>.md."
	}
	return rel + ": read-only, Kira restored it."
}

// Header returns the comment line (newline included, or "") a Kira-created file of kind starts
// with; a proof's sits inside the frontmatter after `---`.
func Header(k Kind) string {
	switch k {
	case KindLinks:
		return "# " + headerLinks + "\n"
	case KindProof:
		return "# " + headerProof + "\n"
	case KindState:
		return "# " + headerState + "\n"
	case KindTask:
		return "# " + headerTask + "\n"
	}
	return ""
}
