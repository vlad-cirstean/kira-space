package adewire

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/door"

// Push channels of AdeTaskService. Payload-free channels invalidate the matching queries.
const (
	ChannelBoard       = "kira:adetask:board" // BoardChangedEvent
	ChannelWorkflows   = "kira:adetask:workflows"
	ChannelRepos       = "kira:adetask:repos"
	ChannelLog         = "kira:adetask:log" // LogEvent
	ChannelSessions    = "kira:adetask:sessions"
	ChannelOpenSession = "kira:adetask:openSession" // OpenSessionEvent, EmitTo
	ChannelFilesOpen   = "kira:adetask:filesOpen"   // FileOpen, EmitTo; a doorbell: the window drains the target for the path
	ChannelReviewAgent = "kira:adetask:reviewAgent" // doorbell, EmitTo: the window pulls ReviewAgentTake
	ChannelReview      = "kira:adetask:review"      // ReviewEvent
	ChannelDbAudit     = door.ChannelDbAudit        // DbAuditEvent
)
