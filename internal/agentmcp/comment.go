package agentmcp

import "context"

// commentReply runs comment.reply: the agent's answer under one review comment of its task.
func (s *Server) commentReply(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	id, resolve := d.str("id"), d.boolean("resolve")
	res, err := s.space.ReplyComment(ctx, call, id, d.raw("text"), resolve)
	if err != nil {
		return oneOut(stateFail(d.action, id, err), "")
	}
	msg := "Reply stored."
	switch {
	case res.Resolved:
		msg = "Reply stored; comment resolved."
	case res.Open && resolve:
		msg = "Not resolved: the user changed it. It comes back with the next review."
	case res.Open:
		msg = "Stays open for the user."
	}
	return oneOut(Item{ID: id, Status: StatusDone, Message: msg}, "")
}
