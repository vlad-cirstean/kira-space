package bridge

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Tables lists a connection's live tables, views and collections for the MCP tab's allow list; an
// unconnected connection fails with the tree's error.
func (s *DbMcpService) Tables(ctx context.Context, args ConnectionsIDArgs) (dbmcp.TablesListing, error) {
	if args.ID == "" {
		return dbmcp.TablesListing{}, ipcerr.Required("id")
	}
	conns, err := s.Deps.Connections.List()
	if err != nil {
		return dbmcp.TablesListing{}, ipcerr.Wrap(err)
	}
	for _, c := range conns {
		if c.ID == args.ID {
			listing, err := dbmcp.ListTables(ctx, s.Deps.Tree, c)
			return listing, ipcerr.Wrap(err)
		}
	}
	return dbmcp.TablesListing{}, ipcerr.NotFoundNamed(args.ID)
}
