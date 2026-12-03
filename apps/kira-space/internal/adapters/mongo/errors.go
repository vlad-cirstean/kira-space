package mongo

import (
	"context"
	"errors"

	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// mapError order: context cancellation (only Connect's real ctx; data-plane calls run detached),
// network/server-selection failure, auth codes (18 AuthenticationFailed, 13 Unauthorized), else E_QUERY.
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	message := err.Error()

	if errors.Is(err, context.Canceled) {
		return adapters.New(adapters.CodeCancelled, message, err)
	}
	if mongodriver.IsNetworkError(err) || mongodriver.IsTimeout(err) {
		return adapters.New(adapters.CodeConnect, message, err)
	}
	var cmdErr mongodriver.CommandError
	if errors.As(err, &cmdErr) && (cmdErr.Code == 18 || cmdErr.Code == 13) {
		return adapters.New(adapters.CodeAuth, message, err)
	}
	return adapters.New(adapters.CodeQuery, message, err)
}
