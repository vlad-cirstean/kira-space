package startupfail

import (
	"fmt"
	"strings"
)

// The body is Advice, a blank line, "Details: <Detail>", a blank line, then a two-line footer with
// this build's version and log folder.
func RenderAlert(msg Message, info Info) (title, body string) {
	var b strings.Builder
	b.WriteString(msg.Advice)
	b.WriteString("\n\nDetails: ")
	b.WriteString(msg.Detail)
	b.WriteString("\n\n")
	b.WriteString(info.AppName)
	b.WriteString(" ")
	b.WriteString(info.Version)
	b.WriteString("\nLog folder: ")
	b.WriteString(info.logsDir())
	return msg.Headline, b.String()
}

// RenderClipboard is the *Copy Details* payload, a superset of the alert: the alert's Detail is
// capped, the clipboard's is not. It carries the step identifier, version, log folder, database
// path and the full error text (fullErr, not msg.Detail).
func RenderClipboard(msg Message, info Info, fullErr error) string {
	errText := ""
	if fullErr != nil {
		errText = fullErr.Error()
	}
	var b strings.Builder
	fmt.Fprintf(&b, "%s %s\n", info.AppName, info.Version)
	fmt.Fprintf(&b, "Step: %s\n", msg.Step)
	fmt.Fprintf(&b, "Log folder: %s\n", info.logsDir())
	fmt.Fprintf(&b, "Database: %s\n", info.dbPath())
	b.WriteString("\n")
	b.WriteString(msg.Headline)
	b.WriteString("\n")
	b.WriteString(msg.Advice)
	b.WriteString("\n\nFull error:\n")
	b.WriteString(errText)
	return b.String()
}
