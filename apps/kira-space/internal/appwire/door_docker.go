package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type dockerDoor struct{ w *Wired }

// dockerContexts lists the contexts exec may name; none before docker is built.
func (w *Wired) dockerContexts() ([]docker.ContextInfo, error) {
	if w.Docker == nil {
		return nil, ipcerr.New(string(ipcerr.CodeUnavailable), "docker is not ready yet")
	}
	return w.Docker.BoundService.Contexts()
}

func (d dockerDoor) Contexts(context.Context, door.Empty) (door.DockerContexts, error) {
	list, err := d.w.dockerContexts()
	if err != nil {
		return door.DockerContexts{}, err
	}
	hosts := make(map[string]string, len(list))
	for _, c := range list {
		hosts[c.Name] = c.Host
	}
	return door.DockerContexts{Hosts: hosts}, nil
}
