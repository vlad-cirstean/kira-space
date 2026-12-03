package kafka

import (
	"context"
	"errors"

	"github.com/twmb/franz-go/pkg/kerr"
	"github.com/twmb/franz-go/pkg/kgo"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// mapError ports errors.ts to *kerr.Error protocol codes. Order: cancellation, connect, timeout, auth,
// unknown topic, E_QUERY default. The default is load-bearing: a topic deleted mid-read is a query-time
// condition.
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	var ae *adapters.Error
	if errors.As(err, &ae) {
		return ae
	}
	message := err.Error()

	// KF-2(c): a cancelled context surfaces from kadm wrapped in a *fmt.wrapError ("operation was
	// canceled"), not always a bare context.Canceled — errors.Is, never a type assertion.
	if errors.Is(err, context.Canceled) {
		return adapters.New(adapters.CodeCancelled, message, err)
	}

	// librdkafka's ERR__ client-local codes have no *kerr.Error equivalent; derive from Go network error
	// types like postgres/mysqlfamily/redis/awscfg.
	if ne := adapters.ClassifyNetError(err); ne.DNS || ne.OpError != nil {
		return adapters.New(adapters.CodeConnect, message, err)
	}
	if errors.Is(err, context.DeadlineExceeded) {
		return adapters.New(adapters.CodeTimeout, message, err)
	}
	if errors.Is(err, kgo.ErrClientClosed) {
		return adapters.New(adapters.CodeConnect, message, err)
	}

	var ke *kerr.Error
	if errors.As(err, &ke) {
		switch ke.Code {
		case kerr.RequestTimedOut.Code:
			return adapters.New(adapters.CodeTimeout, message, err)
		case kerr.SaslAuthenticationFailed.Code, kerr.TopicAuthorizationFailed.Code,
			kerr.GroupAuthorizationFailed.Code, kerr.ClusterAuthorizationFailed.Code:
			return adapters.New(adapters.CodeAuth, message, err)
		case kerr.UnknownTopicOrPartition.Code, kerr.UnknownTopicID.Code:
			return adapters.New(adapters.CodeQuery, message, err)
		}
		return adapters.New(adapters.CodeQuery, message, err)
	}

	return adapters.New(adapters.CodeQuery, message, err)
}
