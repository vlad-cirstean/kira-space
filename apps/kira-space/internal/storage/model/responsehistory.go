package model

import (
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
)

// ResponseHistoryEntry is one api_response_history list row: never a body; ItemID is nil for a
// scratch tab.
type ResponseHistoryEntry struct {
	ID          string  `json:"id"`
	ItemID      *string `json:"itemId"`
	TabID       string  `json:"tabId"`
	SentAt      string  `json:"sentAt"`
	Method      string  `json:"method"`
	URL         string  `json:"url"`
	Environment string  `json:"environment"`
	Status      int     `json:"status"`
	StatusText  string  `json:"statusText"`
	ElapsedMs   int     `json:"elapsedMs"`
	BodyBytes   int     `json:"bodyBytes"`
	StoredBytes int     `json:"storedBytes"`
}

// ResponseHistoryRequest is the stage-1 request stored beside a response: dynamic and non-secret
// {{name}} substituted, secrets left spelled. httpclient Header/Body are reused.
type ResponseHistoryRequest struct {
	Method  string              `json:"method"`
	URL     string              `json:"url"`
	Headers []httpclient.Header `json:"headers"`
	Body    httpclient.Body     `json:"body"`
}

// ResponseHistorySnapshot is one entry's full stored shape: summary Entry, the httpclient.Response
// and per-side cap flags.
type ResponseHistorySnapshot struct {
	Entry                       ResponseHistoryEntry   `json:"entry"`
	Request                     ResponseHistoryRequest `json:"request"`
	Response                    httpclient.Response    `json:"response"`
	BodyStored                  bool                   `json:"bodyStored"`
	BodyStorageTruncated        bool                   `json:"bodyStorageTruncated"`
	RequestBodyStorageTruncated bool                   `json:"requestBodyStorageTruncated"`
	// RequestFieldsElided: urlencoded/form-data values were dropped to fit the history budget
	// (repos/response_history.go).
	RequestFieldsElided bool `json:"requestFieldsElided,omitempty"`
}

// ResponseHistoryRecord is Record's argument: the unresolved stage-1 HttpSendArgs and the
// httpclient.Response.
type ResponseHistoryRecord struct {
	ItemID        string
	TabID         string
	EnvironmentID string
	Method        string
	URL           string
	Headers       []httpclient.Header
	Body          httpclient.Body
	Response      httpclient.Response
}

// Validate checks what SQL cannot, refusing on write (as repos/tabs.go): a non-empty TabID, a
// Method, a Status.
func (r ResponseHistoryRecord) Validate() error {
	if r.TabID == "" {
		return fmt.Errorf("model: response history: tabId is required")
	}
	if r.Method == "" {
		return fmt.Errorf("model: response history: method is required")
	}
	if r.Response.Status < 100 || r.Response.Status > 599 {
		return fmt.Errorf("model: response history: status %d out of range", r.Response.Status)
	}
	return nil
}
