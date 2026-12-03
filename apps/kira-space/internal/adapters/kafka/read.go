package kafka

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/twmb/franz-go/pkg/kadm"
	"github.com/twmb/franz-go/pkg/kgo"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

const (
	pollTimeout   = 1 * time.Second // read.ts's POLL_TIMEOUT_MS, ported as a per-round bound (see readTopic)
	maxEmptyPolls = 2               // read.ts's MAX_EMPTY_POLLS
)

// partitionWindow uses int64 offsets: no JS precision problem, so no safe-integer guard.
type partitionWindow struct {
	Partition int32 `json:"partition"`
	Next      int64 `json:"next"`
	End       int64 `json:"end"` // frozen high watermark for this browse — never re-fetched mid-browse (P10 D6/D7)
}

// kafkaStreamFilter mirrors packages/shared/domain/streamFilter.ts's KafkaStreamFilter wire shape.
type kafkaStreamFilter struct {
	Offset      *string `json:"offset"`
	Partitions  []int32 `json:"partitions"`
	TimestampMs *int64  `json:"timestampMs"`
}

func parseStreamFilter(raw *string) (kafkaStreamFilter, error) {
	if raw == nil {
		return kafkaStreamFilter{}, nil
	}
	var f kafkaStreamFilter
	if err := json.Unmarshal([]byte(*raw), &f); err != nil {
		return kafkaStreamFilter{}, err
	}
	return f, nil
}

// readFingerprintParts covers only topic, pageSize and filter. Field names, tags and order must match
// kafka_test.go scenario 20, since the marshalled JSON is hashed.
type readFingerprintParts struct {
	Topic    string  `json:"topic"`
	PageSize int     `json:"pageSize"`
	Filter   *string `json:"filter"`
}

// headersToPlain folds franz-go's ordered []RecordHeader into a map; a repeated key becomes a []string.
func headersToPlain(headers []kgo.RecordHeader) map[string]any {
	out := map[string]any{}
	for _, h := range headers {
		// A nil header value stays JSON null, distinct from an empty one.
		var value any
		if h.Value != nil {
			text, binary := page.BytesCell(h.Value)
			if binary {
				value = map[string]string{"base64": text}
			} else {
				value = text
			}
		}
		if existing, seen := out[h.Key]; !seen {
			out[h.Key] = value
		} else if list, ok := existing.([]any); ok {
			out[h.Key] = append(list, value)
		} else {
			out[h.Key] = []any{existing, value}
		}
	}
	return out
}

// buildStreamRow is read.ts:281-291's row construction, with E8 applied.
func buildStreamRow(rec *kgo.Record) (page.StreamRow, error) {
	var key *string
	var keyBinary bool
	if rec.Key != nil {
		k, binary := page.BytesCell(rec.Key)
		key, keyBinary = &k, binary
	}
	headersJSON, err := json.Marshal(headersToPlain(rec.Headers))
	if err != nil {
		return page.StreamRow{}, err
	}
	// Partition is a JSON number and offset a JSON string; changing offset to a number would break a cell
	// users read.
	attrsJSON, err := json.Marshal(map[string]any{
		"partition": rec.Partition,
		"offset":    strconv.FormatInt(rec.Offset, 10),
	})
	if err != nil {
		return page.StreamRow{}, err
	}
	var timestamp *string
	if !rec.Timestamp.IsZero() {
		// exact-three-fractional-digits format — never time.RFC3339Nano, which drops trailing
		// zeros.
		t := rec.Timestamp.UTC().Format("2006-01-02T15:04:05.000Z07:00")
		timestamp = &t
	}
	var body *string
	var bodyBinary bool
	if rec.Value != nil {
		v, binary := page.BytesCell(rec.Value)
		body, bodyBinary = &v, binary
	}
	return page.StreamRow{
		Key: key, Headers: string(headersJSON), Attrs: string(attrsJSON), Timestamp: timestamp, Body: body,
		KeyBinary: keyBinary, BodyBinary: bodyBinary,
	}, nil
}

func position(windows []partitionWindow, hasMore bool, fingerprint string, pageSize int) page.PagePosition {
	var nextToken *string
	if hasMore {
		raw, err := json.Marshal(windows)
		if err != nil {
			panic(err) // partitionWindow is a plain struct of ints; cannot fail
		}
		token := adapters.EncodePageToken([]string{string(raw)}, fingerprint)
		nextToken = &token
	}
	return page.PagePosition{Offset: nil, PageSize: pageSize, HasMore: hasMore, NextToken: nextToken, PrevToken: nil, Strategy: "offsetWindow"}
}

// filterPartitions is freshWindows' own partition-filter block: "any of these partitions" — a
// union, not an intersection.
func filterPartitions(partitions []int32, filter kafkaStreamFilter, topic string) ([]int32, error) {
	if len(filter.Partitions) == 0 {
		return partitions, nil
	}
	wanted := make(map[int32]bool, len(filter.Partitions))
	for _, p := range filter.Partitions {
		wanted[p] = true
	}
	selected := make([]int32, 0, len(partitions))
	for _, p := range partitions {
		if wanted[p] {
			selected = append(selected, p)
		}
	}
	if len(selected) == 0 {
		names := make([]string, len(filter.Partitions))
		for i, p := range filter.Partitions {
			names[i] = strconv.FormatInt(int64(p), 10)
		}
		return nil, adapters.T(adapters.CodeQuery, "backend.studio.adapter.kafkaPartitionsMissing.body", map[string]string{"topic": topic, "partitions": strings.Join(names, ", ")}, nil)
	}
	return selected, nil
}

// resolveStartOffsets starts each partition at startsByPartition's offset, adjusted by filter.TimestampMs
// or filter.Offset.
func resolveStartOffsets(ctx context.Context, adm *kadm.Client, topic string, partitions []int32, startsByPartition, endsByPartition map[int32]kadm.ListedOffset, filter kafkaStreamFilter) (map[int32]int64, error) {
	start := make(map[int32]int64, len(partitions))
	for _, p := range partitions {
		start[p] = startsByPartition[p].Offset
	}

	switch {
	case filter.TimestampMs != nil:
		// kadm returns the end offset when no offset follows the timestamp, unlike librdkafka's -1.
		byTs, err := adm.ListOffsetsAfterMilli(ctx, *filter.TimestampMs, topic)
		if err != nil {
			return nil, mapError(err)
		}
		if err := byTs.Error(); err != nil {
			return nil, mapError(err)
		}
		if err := adapters.CheckCancelled(ctx); err != nil {
			return nil, err
		}
		for p, lo := range byTs[topic] {
			if _, ok := start[p]; ok {
				start[p] = lo.Offset
			}
		}
	case filter.Offset != nil:
		requested, err := strconv.ParseInt(*filter.Offset, 10, 64)
		if err != nil {
			return nil, adapters.T(adapters.CodeQuery, "backend.studio.adapter.kafkaOffsetFilterMalformed.body", map[string]string{"filter": *filter.Offset}, nil)
		}
		for _, p := range partitions {
			lo := startsByPartition[p].Offset
			hi := endsByPartition[p].Offset
			clamped := requested
			if requested < lo {
				clamped = lo
			} else if requested > hi {
				clamped = hi
			}
			start[p] = clamped
		}
	}
	return start, nil
}

// freshWindows is only for a fresh browse: a token-continued page's windows are already resolved, and
// re-filtering would be wrong.
func freshWindows(ctx context.Context, adm *kadm.Client, topic string, rawFilter *string) ([]partitionWindow, error) {
	// A nonexistent topic surfaces in ListedOffsets' per-partition Err, not as a returned error; check it
	// to get E_QUERY.
	starts, err := adm.ListStartOffsets(ctx, topic)
	if err != nil {
		return nil, mapError(err)
	}
	if err := starts.Error(); err != nil {
		return nil, mapError(err)
	}
	ends, err := adm.ListEndOffsets(ctx, topic)
	if err != nil {
		return nil, mapError(err)
	}
	if err := ends.Error(); err != nil {
		return nil, mapError(err)
	}
	if err := adapters.CheckCancelled(ctx); err != nil {
		return nil, err
	}

	filter, err := parseStreamFilter(rawFilter)
	if err != nil {
		return nil, adapters.Contract("malformed stream filter", err)
	}

	endsByPartition := ends[topic]
	startsByPartition := starts[topic]
	partitions := make([]int32, 0, len(endsByPartition))
	for p := range endsByPartition {
		partitions = append(partitions, p)
	}
	sort.Slice(partitions, func(i, j int) bool { return partitions[i] < partitions[j] })

	partitions, err = filterPartitions(partitions, filter, topic)
	if err != nil {
		return nil, err
	}

	start, err := resolveStartOffsets(ctx, adm, topic, partitions, startsByPartition, endsByPartition, filter)
	if err != nil {
		return nil, err
	}

	windows := make([]partitionWindow, len(partitions))
	for i, p := range partitions {
		windows[i] = partitionWindow{Partition: p, Next: start[p], End: endsByPartition[p].Offset}
	}
	return windows, nil
}

// advanceWindows applies the end-of-log clamp per poll round. touched holds each fetched partition's
// HighWatermark; recordsThisRound holds records per partition before any page cutoff. A partition is
// drained (its [Next, End) gap holds only non-data offsets: commit markers, compacted or aged-out) only
// when the round delivered zero records for it and its watermark reached the frozen End. "Not page-capped"
// is not enough: franz-go caps each partition fetch at 1 MiB per round (config.go maxPartBytes). The clamp
// runs after delivering rounds, never after a peek poll, which would block for the caller's whole remaining
// context.
func advanceWindows(windows []partitionWindow, touched map[int32]int64, recordsThisRound map[int32]int) {
	for i := range windows {
		w := &windows[i]
		if w.Next >= w.End {
			continue
		}
		if recordsThisRound[w.Partition] > 0 {
			continue
		}
		if hw, ok := touched[w.Partition]; ok && hw >= w.End {
			w.Next = w.End
		}
	}
}

// prepareWindows resolves starting windows (decoded from an "after" token, or freshWindows) and the
// remaining ones with data left.
func prepareWindows(ctx context.Context, adm *kadm.Client, topic string, req adapters.ReadRequest, fingerprint string) (windows, remaining []partitionWindow, err error) {
	if req.Cursor.Mode == "after" {
		keys, err := adapters.DecodePageToken(req.Cursor.Token, fingerprint)
		if err != nil {
			return nil, nil, err
		}
		if len(keys) != 1 {
			return nil, nil, adapters.Contract("malformed page token", nil)
		}
		if err := json.Unmarshal([]byte(keys[0]), &windows); err != nil {
			return nil, nil, adapters.Contract("malformed page token", err)
		}
	} else {
		w, err := freshWindows(ctx, adm, topic, req.Filter)
		if err != nil {
			return nil, nil, err
		}
		windows = w
	}

	for _, w := range windows {
		if w.Next < w.End {
			remaining = append(remaining, w)
		}
	}
	if req.Cursor.Mode == "after" && len(remaining) > 0 {
		if err := assertPositionKept(ctx, adm, topic, remaining); err != nil {
			return nil, nil, err
		}
	}
	return windows, remaining, nil
}

// assertPositionKept refuses a continued page whose next offset the broker has since trimmed away
// (retention or DeleteRecords): reading on would silently skip the removed records.
func assertPositionKept(ctx context.Context, adm *kadm.Client, topic string, remaining []partitionWindow) error {
	starts, err := adm.ListStartOffsets(ctx, topic)
	if err != nil {
		return mapError(err)
	}
	if err := starts.Error(); err != nil {
		return mapError(err)
	}
	for _, w := range remaining {
		if start, ok := starts.Lookup(topic, w.Partition); ok && w.Next < start.Offset {
			return adapters.T(adapters.CodeQuery, "backend.studio.adapter.kafkaPositionLost.body", nil, nil)
		}
	}
	return nil
}

// openBrowseClient uses kgo.ConsumePartitions at each window's Next, never ConsumeTopics or ConsumerGroup:
// the no-group promise is structural.
func openBrowseClient(baseOpts []kgo.Opt, topic string, remaining []partitionWindow) (*kgo.Client, error) {
	partitionOffsets := make(map[int32]kgo.Offset, len(remaining))
	for _, w := range remaining {
		partitionOffsets[w.Partition] = kgo.NewOffset().At(w.Next)
	}
	browseOpts := append(append([]kgo.Opt{}, baseOpts...),
		kgo.ConsumePartitions(map[string]map[int32]kgo.Offset{topic: partitionOffsets}),
		kgo.FetchMaxWait(pollTimeout))
	browse, err := kgo.NewClient(browseOpts...)
	if err != nil {
		return nil, mapError(err)
	}
	return browse, nil
}

// pollRoundResult says whether to keep polling or stop; readTopic itself sets exhaustedByEmptyPolls when
// MAX_EMPTY_POLLS stopped it.
type pollRoundResult int

const (
	pollRoundContinue pollRoundResult = iota
	pollRoundStop
	pollRoundExhausted
)

// pollRound runs one bounded PollRecords round, classifies it, and on success pushes rows and applies the
// advanceWindows clamp. emptyPolls carries across rounds. collected is passed by value so the caller's loop
// condition reads its own assignment.
func pollRound(ctx context.Context, browse *kgo.Client, windows []partitionWindow, cursor map[int32]*partitionWindow, builder *page.StreamPageBuilder, req adapters.ReadRequest, collected int, emptyPolls *int) (int, pollRoundResult, error) {
	// A per-round bound, not the raw op ctx — see readTopic's own comment. Mirrors read.ts's own
	// consumer.setDefaultConsumeTimeout(POLL_TIMEOUT_MS).
	roundCtx, cancel := context.WithTimeout(ctx, pollTimeout)
	fetches := browse.PollRecords(roundCtx, req.PageSize-collected)
	cancel()

	if err := fetches.Err(); err != nil {
		if ctx.Err() != nil {
			// The op's own context is what ended this, not the round's bound.
			return collected, pollRoundStop, adapters.T(adapters.CodeCancelled, "backend.studio.adapter.cancelled.body", nil, ctx.Err())
		}
		if errors.Is(err, kgo.ErrClientClosed) {
			return collected, pollRoundStop, nil // the browse client's own teardown racing this poll
		}
		if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, context.Canceled) {
			// A round's own bound expiring with nothing is indistinguishable from a slow broker: counts
			// toward MAX_EMPTY_POLLS.
			*emptyPolls++
			if *emptyPolls >= maxEmptyPolls {
				return collected, pollRoundExhausted, nil
			}
			return collected, pollRoundContinue, nil
		}
		return collected, pollRoundStop, mapError(err)
	}

	touched := make(map[int32]int64)
	fetches.EachPartition(func(fp kgo.FetchTopicPartition) {
		touched[fp.Partition] = fp.HighWatermark
	})

	recordsThisRound := make(map[int32]int)

	if fetches.NumRecords() == 0 {
		*emptyPolls++
	} else {
		*emptyPolls = 0
		// Counted over every record delivered, before the page-budget break: advanceWindows' zero-records
		// signal must reflect what the broker sent.
		records := fetches.Records()
		for _, rec := range records {
			recordsThisRound[rec.Partition]++
		}
		for _, rec := range records {
			if collected >= req.PageSize {
				break
			}
			w, ok := cursor[rec.Partition]
			if !ok || rec.Offset < w.Next || rec.Offset >= w.End {
				continue
			}
			row, err := buildStreamRow(rec)
			if err != nil {
				return collected, pollRoundStop, mapError(err)
			}
			builder.Push(row)
			collected++
			w.Next = rec.Offset + 1
		}
	}

	advanceWindows(windows, touched, recordsThisRound)

	if fetches.NumRecords() == 0 && *emptyPolls >= maxEmptyPolls {
		return collected, pollRoundExhausted, nil
	}
	return collected, pollRoundContinue, nil
}

// buildPartitionCursor indexes windows by partition for readTopic's poll loop to update in place
// as each partition's Next offset advances.
func buildPartitionCursor(windows []partitionWindow) map[int32]*partitionWindow {
	cursor := make(map[int32]*partitionWindow, len(windows))
	for i := range windows {
		cursor[windows[i].Partition] = &windows[i]
	}
	return cursor
}

// windowsHaveMore reports whether any window still has data left ([Next, End) non-empty).
func windowsHaveMore(windows []partitionWindow) bool {
	for _, w := range windows {
		if w.Next < w.End {
			return true
		}
	}
	return false
}

// clampExhaustedWindows sets every unfinished window's Next to its frozen End; readTopic decides when.
func clampExhaustedWindows(windows []partitionWindow) {
	for i := range windows {
		if windows[i].Next < windows[i].End {
			windows[i].Next = windows[i].End
		}
	}
}

// readTopic's browse client is ephemeral per call (baseOpts plus kgo.ConsumePartitions at exact offsets),
// making the no-group promise structural. Each poll has its own bounded sub-context: PollRecords with
// nothing to deliver retries against FetchMaxWait until its context ends, hanging on an exhausted topic
// with a gap.
func readTopic(ctx context.Context, adm *kadm.Client, baseOpts []kgo.Opt, topic string, req adapters.ReadRequest, op *adapters.OpCtx) (page.StreamPage, error) {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return page.StreamPage{}, err
	}
	if req.Cursor.Mode == "before" {
		return page.StreamPage{}, adapters.T(adapters.CodeUnsupported, "backend.studio.adapter.kafkaForwardOnly.body", nil, nil)
	}
	fingerprint := adapters.RequestFingerprint(readFingerprintParts{Topic: topic, PageSize: req.PageSize, Filter: req.Filter})

	windows, remaining, err := prepareWindows(ctx, adm, topic, req, fingerprint)
	if err != nil {
		return page.StreamPage{}, err
	}
	if len(remaining) == 0 {
		// No client is ever constructed (read.ts:212-215).
		builder := page.NewStreamPageBuilder(nil)
		return builder.Finish(position(windows, false, fingerprint, req.PageSize)), nil
	}
	if err := adapters.CheckCancelled(ctx); err != nil {
		return page.StreamPage{}, err
	}

	op.SetCommand(fmt.Sprintf("browse %s (%d partition(s) of %d)", topic, len(remaining), len(windows)))

	browse, err := openBrowseClient(baseOpts, topic, remaining)
	if err != nil {
		return page.StreamPage{}, err
	}
	defer browse.Close()

	cursor := buildPartitionCursor(windows)

	builder := page.NewStreamPageBuilder(nil)
	collected := 0
	emptyPolls := 0
	// A partition whose last data offset is a commit marker, compacted or aged out makes every poll time
	// out: `hasMore` latches true and each Next click returns a 0-row page after ~2s.
	exhaustedByEmptyPolls := false

pollLoop:
	for collected < req.PageSize && windowsHaveMore(windows) {
		if err := adapters.CheckCancelled(ctx); err != nil {
			return page.StreamPage{}, err
		}

		newCollected, result, roundErr := pollRound(ctx, browse, windows, cursor, builder, req, collected, &emptyPolls)
		collected = newCollected
		if roundErr != nil {
			return page.StreamPage{}, roundErr
		}
		switch result {
		case pollRoundStop:
			break pollLoop // the browse client's own teardown racing this poll — loop end, not an error
		case pollRoundExhausted:
			exhaustedByEmptyPolls = true
			break pollLoop
		}
	}

	if err := adapters.CheckCancelled(ctx); err != nil {
		return page.StreamPage{}, err
	}

	// The per-round clamp never fires when the gap is all non-data offsets and every round failed
	// (DeadlineExceeded, no watermark); see exhaustedByEmptyPolls.
	if exhaustedByEmptyPolls {
		clampExhaustedWindows(windows)
	}

	hasMore := windowsHaveMore(windows)
	return builder.Finish(position(windows, hasMore, fingerprint, req.PageSize)), nil
}

// countTopic is an upper bound from watermarks summed over partitions (compaction and markers leave
// record-less offsets). It sums freshWindows' [Next, End) gaps, so partition and offset/timestamp filters
// scope it like a browse.
func countTopic(ctx context.Context, adm *kadm.Client, topic string, rawFilter *string) (adapters.CountResult, error) {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return adapters.CountResult{}, err
	}
	windows, err := freshWindows(ctx, adm, topic, rawFilter)
	if err != nil {
		return adapters.CountResult{}, err
	}
	if err := adapters.CheckCancelled(ctx); err != nil {
		return adapters.CountResult{}, err
	}

	var total int64
	for _, w := range windows {
		total += w.End - w.Next
	}
	// An offset span is an upper bound: compaction and transaction markers leave offsets with no
	// record behind them.
	return adapters.CountResult{Value: total, Exact: false}, nil
}
