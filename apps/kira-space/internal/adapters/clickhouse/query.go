package clickhouse

import (
	"bufio"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// RunningQuery is query.ts's RunningQuery, keyed on the query_id rather than a thread id or backend
// pid — this adapter's Cancel targets query_id, not a connection-level handle.
type RunningQuery struct {
	QueryID string
}

// TrackQuery registers the query about to run and returns a release, identity-checked by trackerFor so an
// earlier statement settling late cannot unregister a later one.
type TrackQuery func(RunningQuery) (release func())

// nullSentinel is the *Strings JSON literal for a Nullable NULL (verified on 26.3; an empty string stays
// ""). decodeRow honours it only in Nullable columns; read.go uses an isNull flag.
const nullSentinel = "ᴺᵁᴸᴸ"

// nullableColumns reports, per header type, whether a column can hold NULL.
func nullableColumns(types []string) []bool {
	out := make([]bool, len(types))
	for i, t := range types {
		_, out[i] = unwrapType(t)
	}
	return out
}

// decodeRow maps the sentinel to NULL for a Nullable column (or one past the header's types).
func decodeRow(values []string, nullable []bool) []*string {
	out := make([]*string, len(values))
	for i, v := range values {
		if v == nullSentinel && (i >= len(nullable) || nullable[i]) {
			continue
		}
		vv := v
		out[i] = &vv
	}
	return out
}

// buildURL: no persistent session, so every setting is a query parameter. extraParams are bound as
// `param_<name>`, never interpolated into SQL.
func buildURL(h *Handle, queryID string, settings, extraParams map[string]string, readOnly bool) string {
	q := url.Values{}
	q.Set("default_format", defaultFormat)
	q.Set("database", h.DefaultDatabase)
	if queryID != "" {
		q.Set("query_id", queryID)
	}
	if h.settingsAllowed() {
		for k, v := range fixedSettings {
			q.Set(k, v)
		}
		// sent per request, never baked into the client — every data/console/mutation request
		// gets it; Cancel's own KILL QUERY never does (readOnly is always false there).
		if readOnly && h.sendReadonly() {
			q.Set("readonly", "2")
		}
		for k, v := range settings {
			q.Set(k, v)
		}
	}
	for k, v := range extraParams {
		if v == paramNull {
			q.Set("param_"+k, `\N`)
			continue
		}
		if raw, ok := strings.CutPrefix(v, paramRaw); ok {
			q.Set("param_"+k, raw)
			continue
		}
		q.Set("param_"+k, escapeParamValue(v))
	}
	return h.URL + "/?" + q.Encode()
}

// escapeParamValue doubles backslash in `param_<name>` values (the server unescapes after transport
// decoding) and escapes tab, newline and CR.
func escapeParamValue(v string) string {
	return paramEscaper.Replace(v)
}

var paramEscaper = strings.NewReplacer(`\`, `\\`, "\t", `\t`, "\n", `\n`, "\r", `\r`)

func doRequest(ctx context.Context, h *Handle, sql, queryID string, settings, extraParams map[string]string, readOnly bool) (*http.Response, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, buildURL(h, queryID, settings, extraParams, readOnly), strings.NewReader(sql))
	if err != nil {
		return nil, adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	if h.Username != "" {
		req.Header.Set("X-ClickHouse-User", h.Username)
	}
	if h.Password != "" {
		req.Header.Set("X-ClickHouse-Key", h.Password)
	}
	resp, err := h.Client.Do(req)
	if err != nil {
		return nil, mapTransportError(err)
	}
	return resp, nil
}

// maxCellBytes is the app-wide per-cell limit; scanBufferBytes is sized past 64 KiB since a row holds many
// cells.
const (
	maxCellBytes    = 64 * 1024
	scanBufferBytes = 8 * 1024 * 1024
)

// streamRows reads: line 1 names, line 2 types, then one JSON string array (or sentinel) per row. Ends on
// non-2xx, end of body, or a non-JSON line (the `__exception__` trailer).
func streamRows(resp *http.Response, onHeader func(names, types []string), onRow func(values []*string) bool) error {
	defer resp.Body.Close()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		body, _ := io.ReadAll(resp.Body)
		return mapHTTPError(resp.Header.Get("X-ClickHouse-Exception-Code"), string(body))
	}

	scanner := bufio.NewScanner(resp.Body)
	scanner.Buffer(make([]byte, maxCellBytes), scanBufferBytes)
	lineIndex := 0
	var names []string
	var nullable []bool
	for scanner.Scan() {
		line := scanner.Bytes()
		if len(line) == 0 {
			continue
		}
		var values []string
		if err := json.Unmarshal(line, &values); err != nil {
			rest, _ := io.ReadAll(resp.Body)
			trailer := string(line) + "\n" + string(rest)
			return mapExceptionTrailer(trailer)
		}
		switch lineIndex {
		case 0:
			names = values
		case 1:
			nullable = nullableColumns(values)
			onHeader(names, values)
		default:
			// false: the caller has what it needs. Returning closes the body, ending the read.
			if !onRow(decodeRow(values, nullable)) {
				return nil
			}
		}
		lineIndex++
	}
	if err := scanner.Err(); err != nil {
		return adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	return nil
}

// StreamQuery registers with track but never calls op.SetCommand: console.go sets it once per batch and
// read.go before this runs.
func StreamQuery(ctx context.Context, h *Handle, queryID string, sql string, op *adapters.OpCtx, track TrackQuery, settings, params map[string]string, onHeader func(names, types []string), onRow func(values []*string) bool) error {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return err
	}
	release := track(RunningQuery{QueryID: queryID})
	_, err := adapters.RunWithAbortRace(ctx, release, func(reqCtx context.Context) (struct{}, error) {
		resp, err := doRequest(reqCtx, h, sql, queryID, settings, params, h.ReadOnly)
		if err != nil {
			return struct{}{}, err
		}
		return struct{}{}, streamRows(resp, onHeader, onRow)
	})
	return err
}

// RunCommand runs non-row statements by plain POST with no FORMAT: on an INSERT, FORMAT names the input
// format.
func RunCommand(ctx context.Context, h *Handle, queryID string, sql string, op *adapters.OpCtx, track TrackQuery, settings, params map[string]string) (int64, error) {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return 0, err
	}
	release := track(RunningQuery{QueryID: queryID})
	return adapters.RunWithAbortRace(ctx, release, func(reqCtx context.Context) (int64, error) {
		resp, err := doRequest(reqCtx, h, sql, queryID, settings, params, h.ReadOnly)
		if err != nil {
			return 0, err
		}
		defer resp.Body.Close()
		if resp.StatusCode < 200 || resp.StatusCode >= 300 {
			body, _ := io.ReadAll(resp.Body)
			return 0, mapHTTPError(resp.Header.Get("X-ClickHouse-Exception-Code"), string(body))
		}
		// A command's own result body is never shown; drain it unbuffered (a misrouted SELECT can be huge).
		_, _ = io.Copy(io.Discard, resp.Body)
		return writtenRowsFromSummary(resp.Header.Get("X-ClickHouse-Summary")), nil
	})
}

func writtenRowsFromSummary(header string) int64 {
	if header == "" {
		return 0
	}
	var summary struct {
		WrittenRows string `json:"written_rows"`
	}
	if err := json.Unmarshal([]byte(header), &summary); err != nil {
		return 0
	}
	var n int64
	for _, c := range summary.WrittenRows {
		if c < '0' || c > '9' {
			return 0
		}
		n = n*10 + int64(c-'0')
	}
	return n
}

// RunCatalogQuery is the catalog/read entry: calls op.SetCommand(), binds `{name:Type}` params and appends
// `FORMAT JSON` to adapter SQL only.
func RunCatalogQuery[T any](ctx context.Context, h *Handle, queryID string, sql string, op *adapters.OpCtx, track TrackQuery, params map[string]string) ([]T, error) {
	op.SetCommand(sql)
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return nil, err
	}
	release := track(RunningQuery{QueryID: queryID})
	return adapters.RunWithAbortRace(ctx, release, func(reqCtx context.Context) ([]T, error) {
		resp, err := doRequest(reqCtx, h, sql+"\nFORMAT JSON", queryID, nil, params, h.ReadOnly)
		if err != nil {
			return nil, err
		}
		defer resp.Body.Close()
		body, err := io.ReadAll(resp.Body)
		if err != nil {
			return nil, adapters.New(adapters.CodeQuery, err.Error(), err)
		}
		if resp.StatusCode < 200 || resp.StatusCode >= 300 {
			return nil, mapHTTPError(resp.Header.Get("X-ClickHouse-Exception-Code"), string(body))
		}
		var parsed struct {
			Data []T `json:"data"`
		}
		if err := json.Unmarshal(body, &parsed); err != nil {
			return nil, adapters.New(adapters.CodeQuery, err.Error(), err)
		}
		return parsed.Data, nil
	})
}
