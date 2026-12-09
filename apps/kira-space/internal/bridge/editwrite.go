package bridge

import (
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// isEditWriteErr reports whether err is one of codeworkspace.WriteFile's refusals.
func isEditWriteErr(err error) bool {
	for _, target := range []error{
		codeworkspace.ErrConflict, codeworkspace.ErrTooLarge, codeworkspace.ErrNotRegular,
		codeworkspace.ErrInvalidUTF8, codeworkspace.ErrBinary, codeworkspace.ErrGitFile, fileservice.ErrUnsafe,
	} {
		if errors.Is(err, target) {
			return true
		}
	}
	return false
}

// editWriteError maps a codeworkspace.WriteFile failure to its IPC error; nil stays nil.
func editWriteError(err error) error {
	switch {
	case err == nil:
		return nil
	case errors.Is(err, codeworkspace.ErrConflict):
		return ipcerr.T(ipcerr.CodeConflict, "backend.space.codeWorkspace.fileChanged.body", nil)
	case errors.Is(err, codeworkspace.ErrTooLarge):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.saveTooLarge.body", nil)
	case errors.Is(err, codeworkspace.ErrNotRegular):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.notRegularFile.body", nil)
	case errors.Is(err, codeworkspace.ErrInvalidUTF8):
		return ipcerr.Contract("text is not valid UTF-8")
	case errors.Is(err, codeworkspace.ErrBinary):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.saveBinary.body", nil)
	case errors.Is(err, codeworkspace.ErrGitFile):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.gitFile.body", nil)
	case errors.Is(err, fileservice.ErrUnsafe):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.unsafeFile.body", nil)
	}
	return ipcerr.Internal(err.Error())
}
