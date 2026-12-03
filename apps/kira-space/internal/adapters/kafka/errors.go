package kafka

import (
	"context"
	"errors"

	"github.com/twmb/franz-go/pkg/kerr"
	"github.com/twmb/franz-go/pkg/kgo"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// mapError maps *kerr.Error codes in order: cancellation, connect, timeout, auth, unknown topic,
// then E_QUERY; a topic deleted mid-read is a query-time condition.
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	var ae *adapters.Error
	if errors.As(err, &ae) {
		return ae
	}
	message := err.Error()

	// kadm wraps a cancelled context in a *fmt.wrapError, not always bare context.Canceled: use
	// errors.Is.
	if errors.Is(err, context.Canceled) {
		return adapters.New(adapters.CodeCancelled, message, err)
	}

	// librdkafka's ERR__ client-local codes have no *kerr.Error equivalent; derive from Go network
	// errors like postgres and mysqlfamily.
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
