package mysqlfamily

import (
	"errors"
	"strconv"

	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// mapError maps a driver or server error to an *adapters.Error; go-sql-driver has no
// allowPublicKeyRetrieval gate, so no RSA-key branches (errno 45044/45063).
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	message := err.Error()

	var myErr *mysql.MySQLError
	if errors.As(err, &myErr) {
		switch myErr.Number {
		case 1045:
			return withErrno(adapters.New(adapters.CodeAuth, message, err), myErr.Number)
		case 1317:
			return withErrno(adapters.New(adapters.CodeCancelled, message, err), myErr.Number)
		case 1792, 1290:
			return withErrno(adapters.New(adapters.CodeQuery, message, adapters.RefusedWrite(err)), myErr.Number)
		}
		return withErrno(adapters.New(adapters.CodeQuery, message, err), myErr.Number)
	}

	if ne := adapters.ClassifyNetError(err); ne.DNS || ne.Refused || ne.NetTimeout {
		return adapters.New(adapters.CodeConnect, message, err)
	}

	return adapters.New(adapters.CodeQuery, message, err)
}

// withErrno records the server error number as `sqlErrno`, so the console tells parser rejections
// (1064) from later failures.
func withErrno(e *adapters.Error, number uint16) *adapters.Error {
	return e.WithDetails(`{"sqlErrno":` + strconv.Itoa(int(number)) + `}`)
}
