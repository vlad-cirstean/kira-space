package agentmcp

import "github.com/kirathecat/kira-studio/internal/llmprompts"

// SpaceNote tells an agent where each kind of git runs: Bash, state or exec.
func SpaceNote(src llmprompts.Source) string {
	return llmprompts.HeadlessSpaceSuffix.Text(src, llmprompts.NoVars{})
}

func ScriptReport(src llmprompts.Source) string {
	return llmprompts.HeadlessScriptReportSuffix.Text(src, llmprompts.NoVars{})
}
