package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datagrip"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// DataGripService is the importer. The project folder crosses the bridge as a path only (the convention),
// and the decrypted password never crosses it at all, a security property.
type DataGripService struct {
	Deps appcore.Deps
}

type DataGripScanArgs struct {
	Path string `json:"path"`
}

// Scan is first step — file reads only, never a credential store.
func (s *DataGripService) Scan(args DataGripScanArgs) (datagrip.Preview, error) {
	if args.Path == "" {
		return datagrip.Preview{}, ipcerr.Required("path")
	}
	preview, err := datagrip.Scan(args.Path)
	if err != nil {
		// A bad project folder or file (no .idea/dataSources.xml, oversized, malformed) is the user's to fix, not an internal failure.
		return datagrip.Preview{}, ipcerr.BadRequest(err.Error())
	}
	return *preview, nil
}

type DataGripImportArgs struct {
	Path          string   `json:"path"`
	SelectedUUIDs []string `json:"selectedUuids"`
}

// datagripCreator adapts *connections.Service to datagrip.Creator, the one place CreatorInput becomes
// connections.Input, so datagrip never imports connections.
type datagripCreator struct{ svc *connections.Service }

func (c datagripCreator) Create(in datagrip.CreatorInput) (model.ConnectionSummary, error) {
	return c.svc.Create(connections.Input{ConnectionFields: in.ConnectionFields, Password: in.Password})
}

// Import re-parses, fetches and decrypts each selected row's password once, and calls Create through the adapter.
func (s *DataGripService) Import(args DataGripImportArgs) (datagrip.Report, error) {
	if args.Path == "" {
		return datagrip.Report{}, ipcerr.Required("path")
	}
	if len(args.SelectedUUIDs) == 0 {
		return datagrip.Report{}, ipcerr.Required("selectedUuids")
	}
	status := s.Deps.Connections.SecretsStatus()
	report, err := datagrip.Apply(args.Path, args.SelectedUUIDs, status.Available, datagripCreator{svc: s.Deps.Connections})
	if err != nil {
		return datagrip.Report{}, ipcerr.BadRequest(err.Error())
	}
	return report, nil
}
