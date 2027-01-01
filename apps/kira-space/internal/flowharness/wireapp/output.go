package wireapp

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ErrorFields is the parts of a wire error a contract records.
func ErrorFields(ie *ipcerr.Error) (map[string]any, error) {
	out := map[string]any{"code": ie.Code, "message": ie.Message}
	if len(ie.Details) > 0 {
		var d any
		if err := json.Unmarshal(ie.Details, &d); err != nil {
			return nil, err
		}
		out["details"] = d
	}
	return out, nil
}
