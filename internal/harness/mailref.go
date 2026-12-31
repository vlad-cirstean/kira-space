package harness

import "regexp"

// mailRefLine is a delivery ref on a line of its own; an indented copy quoted in a message is not.
var mailRefLine = regexp.MustCompile(`(?m)^\[kira-mail ([A-Za-z0-9]{10})\]\r?$`)

// MailRefLine renders ref as the line a delivery paste ends with.
func MailRefLine(ref string) string { return "[kira-mail " + ref + "]" }

// MailRefs lists the delivery refs prompt holds, in order.
func MailRefs(prompt string) []string {
	var refs []string
	for _, m := range mailRefLine.FindAllStringSubmatch(prompt, -1) {
		refs = append(refs, m[1])
	}
	return refs
}
