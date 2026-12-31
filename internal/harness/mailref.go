package harness

import "regexp"

// mailRefLine is a delivery ref on a line of its own; an indented copy quoted in a message is not.
var mailRefLine = regexp.MustCompile(`(?m)^\[kira-mail ([A-Za-z0-9]{10})\]\r?$`)

// MailRefs lists the delivery refs prompt holds, in order.
func MailRefs(prompt string) []string {
	matches := mailRefLine.FindAllStringSubmatch(prompt, -1)
	if matches == nil {
		return nil
	}
	refs := make([]string, len(matches))
	for i, m := range matches {
		refs[i] = m[1]
	}
	return refs
}
