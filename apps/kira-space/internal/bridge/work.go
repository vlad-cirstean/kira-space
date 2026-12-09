package bridge

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// stopAllRef is the prompt ref of Stop all over every host.
const stopAllRef = "all"

// WorkSource is the live work and the way to end it. *livework.Service satisfies it.
type WorkSource interface {
	Live(ctx context.Context, host string) (livework.Summary, error)
	StopAll(ctx context.Context, host string) error
}

// WorkService answers what is running and stops it: runner-held and local work alike.
type WorkService struct {
	Work    WorkSource
	Prompts *prompts.Router
}

// WorkHostArgs names a host; "" is every host.
type WorkHostArgs struct {
	Host string `json:"host"`
}

// Live counts the work running now.
func (s *WorkService) Live(ctx context.Context, args WorkHostArgs) (livework.Summary, error) {
	return s.Work.Live(ctx, args.Host)
}

func stopWorkRef(host string) string {
	if host == "" {
		return stopAllRef
	}
	return host
}

// AskStopAll opens the Stop all confirmation and reveals it, reopening a window when none is open.
func (s *WorkService) AskStopAll(args WorkHostArgs) error {
	ref := stopWorkRef(args.Host)
	s.Prompts.Open(prompts.Prompt{
		ID: prompts.ID(prompts.KindStopWork, ref), Kind: prompts.KindStopWork, Ref: ref,
		Title: i18n.T("backend.prompt.stopWork.title", map[string]string{"app": s.Prompts.App()}),
	})
	s.Prompts.RevealKind(prompts.KindStopWork)
	return nil
}

// StopAll ends the work of host and closes its confirmation. A failure leaves the confirmation
// up, so the popup can show it.
func (s *WorkService) StopAll(ctx context.Context, args WorkHostArgs) error {
	if err := s.Work.StopAll(ctx, args.Host); err != nil {
		return err
	}
	return s.DismissStopAll(args)
}

// DismissStopAll closes the confirmation without stopping anything.
func (s *WorkService) DismissStopAll(args WorkHostArgs) error {
	s.Prompts.Close(prompts.ID(prompts.KindStopWork, stopWorkRef(args.Host)))
	return nil
}
