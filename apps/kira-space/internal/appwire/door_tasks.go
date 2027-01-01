package appwire

import (
	"context"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type tasksDoor struct{ w *Wired }

func (d tasksDoor) Title(_ context.Context, r door.TaskRef) (door.TaskTitle, error) {
	t, err := d.w.Repos.AdeTasks.GetTask(r.TaskID)
	if errors.Is(err, repos.ErrTaskNotFound) {
		return door.TaskTitle{}, nil
	}
	if err != nil {
		return door.TaskTitle{}, ipcerr.InternalErr(err)
	}
	return door.TaskTitle{Title: t.Title}, nil
}
