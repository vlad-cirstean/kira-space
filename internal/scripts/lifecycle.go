package scripts

import (
	"database/sql"
	"errors"
	"fmt"
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// Collections are run files' `collection` names; an order row is pruned when no run names it.
// Actions edit a file, then reload.

func (l *Loader) setCollection(id, name string) error {
	file := FileName(id)
	set := configfs.NodeSet{Path: []string{"collection"}, Value: name}
	if name == "" {
		set.Unset = true
	}
	e, err := l.folder.Edit(file, func(src []byte) ([]byte, error) {
		out, err := configfs.EditYAML(src, []configfs.NodeSet{set})
		if err != nil {
			return nil, fmt.Errorf("scripts: edit %s: %w", file, err)
		}
		return out, nil
	}, nil)
	var broken *configfs.BrokenError
	var invalid *configfs.InvalidError
	switch {
	case errors.Is(err, configfs.ErrNotFound):
		return fmt.Errorf("scripts: file %s: %w", file, sql.ErrNoRows)
	case errors.As(err, &broken):
		return fmt.Errorf("scripts: %s has a problem (line %d: %s); fix it first: %w",
			file, e.Problem.Line, e.Problem.Message, configfs.ErrInvalid)
	case errors.As(err, &invalid):
		return fmt.Errorf("scripts: the edit makes %s invalid (line %d: %s): %w",
			file, invalid.Problem.Line, invalid.Problem.Message, configfs.ErrInvalid)
	}
	return err
}

func (l *Loader) members(collection string) ([]string, error) {
	list, err := l.o.Repo.List()
	if err != nil {
		return nil, err
	}
	var ids []string
	for _, s := range list {
		if s.Collection == collection {
			ids = append(ids, s.ID)
		}
	}
	return ids, nil
}

func checkCollectionName(name string) (string, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return "", ipcerr.Required("collection")
	}
	if utf8.RuneCountInString(name) > MaxCollectionRunes {
		return "", ipcerr.Contract("collection name is longer than %d characters", MaxCollectionRunes)
	}
	return name, nil
}

type MoveArgs struct {
	ID string `json:"id"`
	// Collection is the target set, "" for ungrouped. A name no run uses yet creates the
	// collection.
	Collection string  `json:"collection"`
	BeforeID   *string `json:"beforeId"`
}

// Move puts a run into a collection (or out of every one) and places it in that set's order.
func (s *Service) Move(args MoveArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	target := strings.TrimSpace(args.Collection)
	if target != "" {
		var err error
		if target, err = checkCollectionName(target); err != nil {
			return err
		}
	}
	l := s.Loader
	rec, err := l.o.Repo.Get(args.ID)
	if err != nil {
		return fail(err)
	}
	if rec == nil {
		return ipcerr.NotFound("run " + args.ID + " does not exist")
	}
	if args.BeforeID != nil && *args.BeforeID == args.ID {
		return ipcerr.Contract("beforeId must differ from id")
	}
	if rec.Collection != target {
		if err := l.setCollection(args.ID, target); err != nil {
			return fail(err)
		}
		l.Reload()
	}
	ids, err := l.members(target)
	if err != nil {
		return fail(err)
	}
	ids = slices.DeleteFunc(ids, func(id string) bool { return id == args.ID })
	at := len(ids)
	if args.BeforeID != nil {
		i := slices.Index(ids, *args.BeforeID)
		if i < 0 {
			return ipcerr.NotFound("run " + *args.BeforeID + " is not in the target set")
		}
		at = i
	}
	ids = slices.Insert(ids, at, args.ID)
	if err := l.o.Repo.Reorder(target, ids); err != nil {
		return fail(err)
	}
	l.Broadcast()
	return nil
}

type RenameCollectionArgs struct {
	Name    string `json:"name"`
	NewName string `json:"newName"`
}

// RenameCollection renames a collection in every member file, keeping its position; nothing is
// written if a member is broken or the name is taken.
func (s *Service) RenameCollection(args RenameCollectionArgs) error {
	newName, err := checkCollectionName(args.NewName)
	if err != nil {
		return err
	}
	if args.Name == "" {
		return ipcerr.Required("name")
	}
	if newName == args.Name {
		return nil
	}
	l := s.Loader
	ids, err := l.members(args.Name)
	if err != nil {
		return fail(err)
	}
	if len(ids) == 0 {
		return ipcerr.NotFound("collection " + args.Name + " does not exist")
	}
	taken, err := l.members(newName)
	if err != nil {
		return fail(err)
	}
	if len(taken) > 0 {
		return ipcerr.BadRequest("collection " + newName + " already exists")
	}
	for _, id := range ids {
		if e, ok := l.folder.Get(FileName(id)); !ok || e.Problem != nil {
			return ipcerr.BadRequest(id + " has a problem; fix it before renaming the collection")
		}
	}
	l.mu.Lock()
	err = s.renameLocked(args.Name, newName, ids)
	l.mu.Unlock()
	l.Reload()
	if err != nil {
		return fail(err)
	}
	return nil
}

func (s *Service) renameLocked(name, newName string, ids []string) error {
	l := s.Loader
	c := kiraschema.ScriptCollections
	ub := l.o.Repo.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.Name, newName)).Where(ub.Equal(c.Name, name))
	if _, err := sqlb.Exec(l.o.Repo.DB, ub); err != nil {
		return fmt.Errorf("scripts: rename collection row: %w", err)
	}
	var done []string
	for _, id := range ids {
		if err := l.setCollection(id, newName); err != nil {
			return fmt.Errorf("scripts: rename stopped at %s (renamed: %s): %w", FileName(id), strings.Join(done, ", "), err)
		}
		done = append(done, FileName(id))
	}
	return nil
}

type DeleteCollectionArgs struct {
	Name string `json:"name"`
}

// DeleteCollection deletes every run in the collection (file, row, saved secrets, automations
// folder), broken member files included.
func (s *Service) DeleteCollection(args DeleteCollectionArgs) error {
	if args.Name == "" {
		return ipcerr.Required("name")
	}
	ids, err := s.Loader.members(args.Name)
	if err != nil {
		return fail(err)
	}
	if len(ids) == 0 {
		return ipcerr.NotFound("collection " + args.Name + " does not exist")
	}
	var done []string
	for _, id := range ids {
		if err := s.Loader.Delete(id); err != nil {
			return fail(fmt.Errorf("scripts: delete collection stopped at %s (deleted: %s): %w", FileName(id), strings.Join(done, ", "), err))
		}
		done = append(done, FileName(id))
	}
	return nil
}
