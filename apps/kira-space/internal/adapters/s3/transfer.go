package s3

import (
	"context"
	"io"
	"os"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/s3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// downloadObject is the only code writing to a user's filesystem. Order: CheckNotStarted (a cancelled op
// creates no file), op.SetCommand, HeadObject (a real "no such object" before any file), fileservice Create
// (atomic temp sibling), GetObject, io.Copy (the op's ctx goes straight to the SDK, never RunWithAbortRace,
// so cancel stops writing), Commit (sync, rename, sync folder; never retried). Any error before Commit
// discards the temp file.
func downloadObject(ctx context.Context, client *s3.Client, bucket, key, destPath string, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return model.ObjectTransferResult{}, err
	}
	op.SetCommand("GetObject s3://" + bucket + "/" + key + " -> " + destPath)

	if _, err := client.HeadObject(ctx, &s3.HeadObjectInput{Bucket: aws.String(bucket), Key: aws.String(key)}); err != nil {
		return model.ObjectTransferResult{}, mapError(err)
	}

	pending, err := fileservice.Host().Create(destPath, fileservice.WriteOptions{})
	if err != nil {
		return model.ObjectTransferResult{}, mapError(err)
	}

	res, err := client.GetObject(ctx, &s3.GetObjectInput{Bucket: aws.String(bucket), Key: aws.String(key)})
	if err != nil {
		_ = pending.Discard()
		return model.ObjectTransferResult{}, mapError(err)
	}
	if res.Body == nil {
		_ = pending.Discard()
		return model.ObjectTransferResult{}, mapError(errNoBody(key))
	}
	defer res.Body.Close()

	n, err := io.Copy(pending, res.Body)
	if err != nil {
		_ = pending.Discard()
		return model.ObjectTransferResult{}, mapError(err)
	}
	if _, err := pending.Commit(); err != nil {
		return model.ObjectTransferResult{}, mapError(err)
	}

	return model.ObjectTransferResult{Bytes: n}, nil
}

type queryError string

func (e queryError) Error() string { return string(e) }

func errNoBody(key string) error { return queryError(key + " has no body to download") }

// openUploadBody stats the file before any network call, so a missing, unreadable or over-limit file fails
// before PutObject. A seekable body of known length lets the SDK checksum by seeking (no aws-chunked path).
// The caller closes it (applyInsert): a leaked fd is real in Go.
func openUploadBody(sourcePath string) (*os.File, int64, error) {
	info, err := fileservice.Host().Stat(sourcePath)
	if err != nil {
		return nil, 0, adapters.New(adapters.CodeQuery, "could not read local file "+sourcePath+": "+err.Error(), err)
	}
	// A named pipe blocks os.Open outside ctx, and a device such as /dev/zero stats as 0 bytes.
	if !info.Mode.IsRegular() {
		return nil, 0, adapters.New(adapters.CodeQuery, "local path "+sourcePath+" is not a regular file", nil)
	}
	if info.Size > int64(page.ObjectUploadMaxBytes) {
		return nil, 0, adapters.New(adapters.CodeUnsupported,
			"file is "+formatBytes(info.Size)+", over the "+formatBytes(int64(page.ObjectUploadMaxBytes))+" single-upload limit — multipart upload is not supported", nil)
	}
	f, _, err := fileservice.Host().Open(sourcePath)
	if err != nil {
		return nil, 0, adapters.New(adapters.CodeQuery, "could not read local file "+sourcePath+": "+err.Error(), err)
	}
	return f, info.Size, nil
}
