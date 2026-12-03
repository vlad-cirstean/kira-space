package redis

import (
	"context"
	"errors"
	"regexp"

	goredis "github.com/redis/go-redis/v9"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

var authPrefixRE = regexp.MustCompile(`(?i)^(NOAUTH|WRONGPASS|NOPERM)\b|invalid password`)

// mapError maps driver errors to the closed AdapterError code set, keeping the server's message verbatim.
// go-redis's net.OpError, DNSError and context errors cover connection failures, so no message-text
// matching.
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	message := err.Error()

	if errors.Is(err, context.Canceled) {
		return adapters.New(adapters.CodeCancelled, message, err)
	}

	var redisErr goredis.Error
	if errors.As(err, &redisErr) {
		if authPrefixRE.MatchString(message) {
			return adapters.New(adapters.CodeAuth, message, err)
		}
		return adapters.New(adapters.CodeQuery, message, err)
	}

	if ne := adapters.ClassifyNetError(err); ne.IsNetError {
		if ne.NetTimeout {
			return adapters.New(adapters.CodeTimeout, message, err)
		}
		return adapters.New(adapters.CodeConnect, message, err)
	}
	if errors.Is(err, goredis.ErrClosed) {
		return adapters.New(adapters.CodeConnect, message, err)
	}

	return adapters.New(adapters.CodeQuery, message, err)
}
