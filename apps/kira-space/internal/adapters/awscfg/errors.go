package awscfg

import (
	"context"
	"errors"
	"os"

	awsconfig "github.com/aws/aws-sdk-go-v2/config"
	smithy "github.com/aws/smithy-go"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// Union of sqs and s3 E_AUTH lists plus S3's InvalidAccessKeyId (SigV4 rejects an unknown access key
// identically for both).
var authErrorCodes = map[string]bool{
	"UnrecognizedClientException": true,
	"InvalidClientTokenId":        true,
	"AccessDenied":                true,
	"SignatureDoesNotMatch":       true,
	"InvalidAccessKeyId":          true,
}

// MapError is the shared table. Dispatch order: cancellation, auth, timeout, connect, E_QUERY default.
func MapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	var ae *adapters.Error
	if errors.As(err, &ae) {
		return ae
	}
	message := err.Error()

	// AWS-1(e)/AWS-3(e) confirmed: the SDK wraps a cancelled context through
	// *smithy.OperationError with %w, so errors.Is still finds context.Canceled underneath.
	if errors.Is(err, context.Canceled) {
		return adapters.New(adapters.CodeCancelled, message, err)
	}

	var profileErr awsconfig.SharedConfigProfileNotExistError
	if errors.As(err, &profileErr) {
		return adapters.New(adapters.CodeAuth, message, err)
	}

	var apiErr smithy.APIError
	if errors.As(err, &apiErr) {
		if authErrorCodes[apiErr.ErrorCode()] {
			return adapters.New(adapters.CodeAuth, message, err)
		}
		if apiErr.ErrorCode() == "RequestTimeout" {
			return adapters.New(adapters.CodeTimeout, message, err)
		}
	}

	if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, os.ErrDeadlineExceeded) {
		return adapters.New(adapters.CodeTimeout, message, err)
	}

	if ne := adapters.ClassifyNetError(err); ne.DNS || ne.OpError != nil {
		return adapters.New(adapters.CodeConnect, message, err)
	}

	return adapters.New(adapters.CodeQuery, message, err)
}
