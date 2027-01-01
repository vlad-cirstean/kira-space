package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/prepared"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// IDArgs names one prepared item.
type IDArgs struct {
	ID string `json:"id"`
}

// PreparedService hands the window the text an agent prepared, once per item.
type PreparedService struct{ Store *prepared.Store }

// Take returns and removes the item behind a prepared prompt; args.ID is the prompt's Ref.
func (s *PreparedService) Take(args IDArgs) (prepared.Item, error) {
	if args.ID == "" {
		return prepared.Item{}, ipcerr.Required("id")
	}
	it, ok := s.Store.Take(args.ID)
	if !ok {
		return prepared.Item{}, ipcerr.NotFoundNamed("prepared item")
	}
	return it, nil
}
