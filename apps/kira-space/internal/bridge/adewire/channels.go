package adewire

// Push channels of AdeTaskService. Payload-free channels invalidate the matching queries.
const (
	ChannelBoard       = "kira:adetask:board" // BoardChangedEvent
	ChannelWorkflows   = "kira:adetask:workflows"
	ChannelRepos       = "kira:adetask:repos"
	ChannelLog         = "kira:adetask:log" // LogEvent
	ChannelSessions    = "kira:adetask:sessions"
	ChannelOpenSession = "kira:adetask:openSession" // OpenSessionEvent, EmitTo
	ChannelFilesOpen   = "kira:adetask:filesOpen"   // FileOpen, EmitTo; a doorbell: the window drains the target for the path
	ChannelReview      = "kira:adetask:review"      // ReviewEvent
	ChannelUpdates     = "kira:adetask:updates"     // payload-free: tracked item updates changed
	ChannelDbAudit     = "kira:adetask:dbAudit"     // DbAuditEvent
)
