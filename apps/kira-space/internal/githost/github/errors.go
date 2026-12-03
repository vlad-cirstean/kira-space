package github

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
	"strings"
)

// apiErrorBody is `gh api`'s JSON error body on non-2xx; the HTTP status is only in stderr's "gh:
// <message> (HTTP <code>)" trailer.
type apiErrorBody struct {
	Message string            `json:"message"`
	Errors  []json.RawMessage `json:"errors"`
}

// httpStatusFromStderr extracts the status from gh's stderr trailer.
func httpStatusFromStderr(stderr string) (int, bool) {
	idx := strings.LastIndex(stderr, "(HTTP ")
	if idx < 0 {
		return 0, false
	}
	rest := stderr[idx+len("(HTTP "):]
	end := strings.IndexByte(rest, ')')
	if end < 0 {
		return 0, false
	}
	code, err := strconv.Atoi(strings.TrimSpace(rest[:end]))
	if err != nil {
		return 0, false
	}
	return code, true
}

// reasonUnreadable reports exit-0 output that is not the needed JSON.
const reasonUnreadable = "GitHub returned an unreadable response"

// A func: the cap is a test-lowerable var, so the message must follow it.
func tooLargeReason() string {
	return fmt.Sprintf("GitHub's response was over %d MiB, too large to read", maxStdoutBytes>>20)
}

// classify is the one place an HTTP status or gh exit code is interpreted; ctxErr first, so a
// cancellation is no GitHub failure.
func classify(host string, res Result, runErr, ctxErr error) Status {
	if ctxErr != nil {
		return Status{Kind: KindNotFound, Host: host, Reason: "cancelled"}
	}
	if errors.Is(runErr, context.DeadlineExceeded) {
		return Status{Kind: KindNotFound, Host: host, Reason: "gh api did not respond within 10s"}
	}
	if runErr != nil {
		return Status{Kind: KindNotFound, Host: host, Reason: "gh could not be started: " + runErr.Error()}
	}
	if res.StdoutTruncated {
		return Status{Kind: KindForbidden, Host: host, Reason: tooLargeReason()}
	}
	if res.ExitCode == 0 {
		return Status{Kind: KindOK, Host: host}
	}

	stderr := string(res.Stderr)
	lower := strings.ToLower(stderr)
	status, hasStatus := httpStatusFromStderr(stderr)

	message := apiErrorMessage(res.Stdout)

	switch {
	case hasStatus && status == 401:
		return Status{Kind: KindUnauthenticated, Host: host, Reason: "GitHub rejected the request — run `gh auth login`"}
	case hasStatus && status == 403 && (strings.Contains(lower, "rate limit") || strings.Contains(lower, "api rate limit")):
		return Status{Kind: KindForbidden, Host: host, Reason: "GitHub API rate limit exhausted — try again later"}
	case hasStatus && status == 403 && (strings.Contains(lower, "saml") || strings.Contains(lower, "sso")):
		return Status{Kind: KindForbidden, Host: host, Reason: "this organization requires SSO authorization for your token"}
	case hasStatus && status == 403:
		return Status{Kind: KindForbidden, Host: host, Reason: reasonOrDefault(message, "your token lacks the required scope")}
	case hasStatus && status == 429:
		return Status{Kind: KindForbidden, Host: host, Reason: "GitHub API rate limit exhausted — try again later"}
	case hasStatus && status == 404:
		return gone(host)
	case hasStatus && status == 422:
		return Status{Kind: KindForbidden, Host: host, Reason: reasonOrDefault(validationMessage(res.Stdout), "GitHub refused the request")}
	case hasStatus && status >= 500:
		return Status{Kind: KindForbidden, Host: host, Reason: "GitHub did not answer — try again later"}
	default:
		return Status{Kind: KindForbidden, Host: host, Reason: reasonOrDefault(message, "GitHub did not answer — try again later")}
	}
}

func apiErrorMessage(stdout []byte) string {
	var body apiErrorBody
	if err := json.Unmarshal(stdout, &body); err != nil {
		return ""
	}
	return body.Message
}

// validationMessage is a 422 body's first errors entry (string or object message), else the body's
// message.
func validationMessage(stdout []byte) string {
	var body apiErrorBody
	if err := json.Unmarshal(stdout, &body); err != nil {
		return ""
	}
	if len(body.Errors) > 0 {
		var text string
		if json.Unmarshal(body.Errors[0], &text) == nil && text != "" {
			return text
		}
		var obj struct {
			Message string `json:"message"`
		}
		if json.Unmarshal(body.Errors[0], &obj) == nil && obj.Message != "" {
			return obj.Message
		}
	}
	return body.Message
}

func reasonOrDefault(message, fallback string) string {
	if message != "" {
		return message
	}
	return fallback
}

// isRateLimited reports a rate-limited forbidden, the only reason that arms the breaker.
func isRateLimited(s Status) bool {
	return s.Kind == KindForbidden && strings.Contains(strings.ToLower(s.Reason), "rate limit")
}
