package testsupport

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Serve starts one seeded fixture outside a test binary, for the GPUI app specs; stop ends the
// container.
func Serve(kind string) (cfg model.ResolvedConnectionConfig, stop func(), err error) {
	ctx := context.Background()
	switch kind {
	case "postgres":
		f, err := startPostgres()
		if err != nil {
			return cfg, nil, err
		}
		return f.Config, func() { _ = f.container.Terminate(ctx) }, nil
	case "mariadb":
		f, err := startMariadb()
		if err != nil {
			return cfg, nil, err
		}
		return f.Config, func() { _ = f.container.Terminate(ctx) }, nil
	case "kafka":
		f, err := startKafka()
		if err != nil {
			return cfg, nil, err
		}
		return f.Config, func() {
			f.Client.Close()
			_ = f.container.Terminate(ctx)
		}, nil
	}
	return cfg, nil, fmt.Errorf("unknown kind %q", kind)
}
