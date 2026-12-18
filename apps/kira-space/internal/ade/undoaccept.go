package ade

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"path"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// undoaccept.go: the user reverts a change Kira accepted without asking.

// UndoAccept puts the files of an auto.accept event back to the copies it replaced and makes them
// the accepted ones. It refuses a second undo and any file changed since.
func (b *TaskBoard) UndoAccept(ctx context.Context, taskID, eventID string) error {
	df := b.files
	if df == nil {
		return invalid("task files are off")
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	defer df.dropDisk(taskID)
	rows, err := b.deps.Tasks.Events(taskID)
	if err != nil {
		return err
	}
	d, err := acceptedEvent(rows, eventID)
	if err != nil {
		return err
	}
	if len(d.Prior) == 0 || b.files.blobs == nil {
		return invalid("no earlier copy was kept")
	}
	if err := df.checkUnchanged(taskID, d.After); err != nil {
		return err
	}
	st, err := df.open(taskID)
	if err != nil {
		return err
	}
	ctx = withDetailsSession(b.ctxWithTask(ctx, taskID), detailsSession{role: taskfiles.RoleUser})
	if err := b.restorePrior(ctx, st, d.Prior); err != nil {
		return err
	}
	if err := adoptPrior(ctx, df, taskID, d.Prior); err != nil {
		return err
	}
	if err := b.appendEvent(taskID, model.AdeEventAutoUndo, eventActor{role: model.AdeActorUser}, eventData{Path: d.Path, UndoOf: eventID}); err != nil {
		return err
	}
	b.mirrorTask(taskID, userMirror)
	b.notifyBoardNow(taskChanged(taskID))
	return nil
}

// acceptedEvent is the data of the auto.accept event eventID; it refuses one already undone.
func acceptedEvent(rows []model.AdeTaskEvent, eventID string) (eventData, error) {
	var ev *model.AdeTaskEvent
	for i := range rows {
		switch {
		case rows[i].ID == eventID && rows[i].Kind == model.AdeEventAutoAccept:
			ev = &rows[i]
		case rows[i].Kind == model.AdeEventAutoUndo:
			var u eventData
			if json.Unmarshal([]byte(rows[i].Data), &u) == nil && u.UndoOf == eventID {
				return eventData{}, invalid("already undone")
			}
		}
	}
	if ev == nil {
		return eventData{}, ipcerr.NotFoundNamed("event")
	}
	var d eventData
	if err := json.Unmarshal([]byte(ev.Data), &d); err != nil {
		return eventData{}, fmt.Errorf("ade: undo accept: %w", err)
	}
	return d, nil
}

// checkUnchanged refuses when a file of after no longer holds the accepted copy.
func (df *detailsFiles) checkUnchanged(taskID string, after []taskfiles.BlobRef) error {
	index, err := df.idx.Files(taskID)
	if err != nil {
		return err
	}
	current := make(map[string]string, len(index))
	for _, r := range index {
		current[r.RelPath] = r.AcceptedSHA256
	}
	for _, a := range after {
		if current[a.Path] != a.SHA256 {
			return fmt.Errorf("%w: %s changed since; open the file", ErrWorkingChanged, a.Path)
		}
	}
	return nil
}

// restorePrior writes each earlier copy back, or removes a file the accept created.
func (b *TaskBoard) restorePrior(ctx context.Context, st store.Store, prior []taskfiles.BlobRef) error {
	for _, p := range prior {
		if p.SHA256 == "" {
			if err := st.Remove(ctx, p.Path); err != nil && !isNotExist(err) {
				return err
			}
			continue
		}
		data, ok, err := b.files.blobs.Get(p.SHA256)
		if err != nil {
			return err
		}
		if !ok {
			return invalid("the earlier copy of %s is gone", path.Base(p.Path))
		}
		if _, err := st.WriteAtomic(ctx, p.Path, data, nil); err != nil {
			return err
		}
	}
	return nil
}

// adoptPrior makes the restored files the accepted ones, one adopt per proof slug.
func adoptPrior(ctx context.Context, df *detailsFiles, taskID string, prior []taskfiles.BlobRef) error {
	adopted := map[string]bool{}
	for _, p := range prior {
		key := p.Path
		if c := taskfiles.Classify(p.Path); c.Slug != "" {
			key = "proofs/" + c.Slug
		}
		if adopted[key] {
			continue
		}
		adopted[key] = true
		if err := df.svc.Adopt(ctx, taskID, p.Path, string(taskfiles.RoleUser)); err != nil {
			return fmt.Errorf("%s: %w", p.Path, err)
		}
	}
	return nil
}

func isNotExist(err error) bool { return errors.Is(err, store.ErrNotExist) }
