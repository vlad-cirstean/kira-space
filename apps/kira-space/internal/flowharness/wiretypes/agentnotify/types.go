// Package agentnotify is the test copy of the wire types of apps/kira-space/internal/agentnotify.
package agentnotify

type Kind string

const KindFinished Kind = "finished"
const KindNeedsInput Kind = "needs-input"
const KindAutomation Kind = "automation"
const KindTest Kind = "test"
