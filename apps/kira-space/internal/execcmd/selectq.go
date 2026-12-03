package execcmd

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"reflect"
	"runtime/metrics"
	"strconv"
	"strings"
	"time"

	"github.com/itchyny/gojq"
)

const (
	// SelectExprMax bounds a jq expression.
	SelectExprMax = 1000
	// SelectOutputMax bounds the JSON a filter returns.
	SelectOutputMax = 64 << 10
	selectTimeout   = 2 * time.Second
	// selectHeapMax is how far the process heap may grow while a filter runs.
	selectHeapMax = 256 << 20
	// selectMulMax is the largest literal factor `*` accepts: gojq builds a repeated string in one step,
	// so a large factor allocates gigabytes before the timeout or any output check can run.
	selectMulMax = 16
)

// CompileSelect parses and compiles a jq expression with no options: no environment loader, no module
// loader and no input iterator, so env and $ENV are empty and input, inputs, import and include fail.
func CompileSelect(expr string) (*gojq.Code, error) {
	if strings.TrimSpace(expr) == "" {
		return nil, errors.New("select is empty")
	}
	if len(expr) > SelectExprMax {
		return nil, fmt.Errorf("select is %d bytes; the limit is %d", len(expr), SelectExprMax)
	}
	q, err := gojq.Parse(expr)
	if err != nil {
		return nil, fmt.Errorf("select is not valid jq: %w", err)
	}
	if err := checkMul(reflect.ValueOf(q)); err != nil {
		return nil, err
	}
	code, err := gojq.Compile(q)
	if err != nil {
		return nil, fmt.Errorf("select is not valid jq: %w", err)
	}
	return code, nil
}

// checkMul refuses `*` and `*=` unless one operand is a small number literal. The sole other use is object
// merge, rare in a filter over command output.
func checkMul(v reflect.Value) error {
	switch v.Kind() {
	case reflect.Pointer, reflect.Interface:
		if v.IsNil() {
			return nil
		}
		if q, ok := v.Interface().(*gojq.Query); ok && (q.Op == gojq.OpMul || q.Op == gojq.OpUpdateMul) {
			if !smallFactor(q.Left) && !smallFactor(q.Right) {
				return fmt.Errorf("select uses * on values: one side must be a number literal up to %d (a repeated string can fill memory)", selectMulMax)
			}
		}
		return checkMul(v.Elem())
	case reflect.Struct:
		for i := range v.NumField() {
			if err := checkMul(v.Field(i)); err != nil {
				return err
			}
		}
	case reflect.Slice:
		for i := range v.Len() {
			if err := checkMul(v.Index(i)); err != nil {
				return err
			}
		}
	}
	return nil
}

func smallFactor(q *gojq.Query) bool {
	if q == nil || q.Term == nil || q.Term.Type != gojq.TermTypeNumber || len(q.Term.SuffixList) > 0 {
		return false
	}
	n, err := strconv.ParseFloat(q.Term.Number, 64)
	return err == nil && n <= selectMulMax
}

var errSelectHeap = errors.New("select used too much memory")

func heapObjects() uint64 {
	sample := []metrics.Sample{{Name: "/memory/classes/heap/objects:bytes"}}
	metrics.Read(sample)
	if sample[0].Value.Kind() != metrics.KindUint64 {
		return 0
	}
	return sample[0].Value.Uint64()
}

func heapOver(base, limit uint64) bool {
	h := heapObjects()
	return h > base && h-base > limit
}

// watchHeap cancels a run whose allocations grow the heap past selectHeapMax above base, read before the run starts. A single huge allocation is
// already refused at compile time; this catches loops that build one gradually.
func watchHeap(ctx context.Context, cancel context.CancelCauseFunc, base, limit uint64) {
	t := time.NewTicker(10 * time.Millisecond)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			if heapOver(base, limit) {
				cancel(errSelectHeap)
				return
			}
		}
	}
}

// spend subtracts a lower bound of v's JSON size from left and reports whether budget remains, so an
// oversized value is refused before json.Marshal copies it.
func spend(v any, left *int) bool {
	switch x := v.(type) {
	case string:
		*left -= len(x) + 2
	case map[string]any:
		for k, e := range x {
			*left -= len(k) + 4
			if *left < 0 || !spend(e, left) {
				return false
			}
		}
	case []any:
		for _, e := range x {
			*left--
			if *left < 0 || !spend(e, left) {
				return false
			}
		}
	default:
		*left--
	}
	return *left >= 0
}

// RunValues runs code on input under a 2 s timeout and returns every output. Output over SelectOutputMax JSON
// bytes is an error.
func RunValues(ctx context.Context, code *gojq.Code, input any) ([]any, error) {
	return runValues(ctx, code, input, selectHeapMax)
}

// runGate admits one filter run at a time. The heap watchdog reads process-wide heap, so concurrent runs
// would charge each other's allocations to themselves; serialised, growth during a run is its own, and
// only a 256 MiB surge elsewhere in the process could still trip it.
var runGate = make(chan struct{}, 1)

func runValues(ctx context.Context, code *gojq.Code, input any, heapMax uint64) ([]any, error) {
	select {
	case runGate <- struct{}{}:
		defer func() { <-runGate }()
	case <-ctx.Done():
		return nil, ctx.Err()
	}
	ctx, cancelT := context.WithTimeout(ctx, selectTimeout)
	defer cancelT()
	ctx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	base := heapObjects()
	go watchHeap(ctx, cancel, base, heapMax)
	var outs []any
	size, left := 0, SelectOutputMax
	over := fmt.Errorf("select output over %d KiB; narrow the filter", SelectOutputMax>>10)
	iter := code.RunWithContext(ctx, input)
	for {
		v, ok := iter.Next()
		if !ok {
			return outs, nil
		}
		if err, isErr := v.(error); isErr {
			var halt *gojq.HaltError
			switch {
			case errors.As(err, &halt):
				return nil, errors.New("select ran halt, which is not allowed")
			// gojq refuses a huge value itself; the heap check keeps that error from racing the watchdog tick.
			case errors.Is(context.Cause(ctx), errSelectHeap), heapOver(base, heapMax):
				return nil, errSelectHeap
			case errors.Is(err, context.DeadlineExceeded):
				return nil, fmt.Errorf("select ran over %s", selectTimeout)
			}
			return nil, err
		}
		if !spend(v, &left) {
			return nil, over
		}
		b, err := json.Marshal(v)
		if err != nil {
			return nil, fmt.Errorf("select output is not JSON: %w", err)
		}
		if size += len(b); size > SelectOutputMax {
			return nil, over
		}
		outs = append(outs, v)
	}
}

// RunSelect runs code on input. One output returns as is, several as an array, none as null.
func RunSelect(ctx context.Context, code *gojq.Code, input any) (any, error) {
	outs, err := RunValues(ctx, code, input)
	switch {
	case err != nil:
		return nil, err
	case len(outs) == 0:
		return nil, nil
	case len(outs) == 1:
		return outs[0], nil
	}
	return outs, nil
}

// RunKeep runs code on input and returns its one value as JSON. No value, several, null and an empty string
// are errors: a kept value must be something.
func RunKeep(ctx context.Context, code *gojq.Code, input any) (json.RawMessage, error) {
	outs, err := RunValues(ctx, code, input)
	if err != nil {
		return nil, err
	}
	switch {
	case len(outs) == 0:
		return nil, errors.New("the filter gave no value")
	case len(outs) > 1:
		return nil, fmt.Errorf("keep needs one value; the filter gave %d", len(outs))
	}
	if s, isStr := outs[0].(string); outs[0] == nil || isStr && s == "" {
		return nil, errors.New("the filter gave null or an empty string")
	}
	return json.Marshal(outs[0])
}

// SelectInput is what a filter reads for body: the parsed value when body is a JSON object or array ("json"),
// otherwise body as one string ("text").
func SelectInput(body string) (input any, mode string) {
	if v, ok := parseJSONBody(body); ok {
		return v, "json"
	}
	return body, "text"
}

// SelectResult is what the agent gets back from a filter.
type SelectResult struct {
	Select SelectInfo `json:"select"`
	Output any        `json:"output"`
	Note   string     `json:"note"`
}

// SelectInfo states how the filter ran.
type SelectInfo struct {
	// Mode is "json" when the body parsed as JSON, otherwise "text" (the filter got the body as one string).
	Mode       string `json:"mode"`
	InputBytes int    `json:"inputBytes"`
	Truncated  bool   `json:"truncated"`
}

const textHint = `response is text, not JSON; use split("\n") to work with lines`

// Select runs a compiled filter on body. A body that parses as JSON goes in parsed; any other text goes in as
// one string. truncated says the caller already cut body to its last lines.
func Select(ctx context.Context, code *gojq.Code, body string, truncated bool) (SelectResult, error) {
	input, mode := SelectInput(body)
	return SelectParsed(ctx, code, input, mode, len(body), truncated)
}

// SelectParsed is Select on a body SelectInput already parsed, so a caller that also keeps from it decodes once.
// bodyLen is the body's byte length.
func SelectParsed(ctx context.Context, code *gojq.Code, input any, mode string, bodyLen int, truncated bool) (SelectResult, error) {
	res := SelectResult{Select: SelectInfo{Mode: mode, InputBytes: bodyLen, Truncated: truncated}}
	out, err := RunSelect(ctx, code, input)
	if err != nil {
		if res.Select.Mode == "text" && textShapeError(err) {
			return res, fmt.Errorf("%w. %s", err, textHint)
		}
		return res, err
	}
	res.Output = out
	res.Note = fmt.Sprintf("filter ran on %s, %s", res.Select.Mode, sizeText(bodyLen))
	if truncated {
		res.Note += "; body over the 2 MiB cap, last lines kept"
	}
	return res, nil
}

func parseJSONBody(body string) (any, bool) {
	trimmed := strings.TrimSpace(body)
	if trimmed == "" {
		return nil, false
	}
	dec := json.NewDecoder(strings.NewReader(trimmed))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil || dec.More() {
		return nil, false
	}
	// A bare string, number or literal is a valid JSON document but reads as text to an agent.
	switch v.(type) {
	case map[string]any, []any:
		return v, true
	}
	return nil, false
}

func textShapeError(err error) bool {
	m := err.Error()
	return strings.Contains(m, "expected an object but got: string") ||
		strings.Contains(m, "expected an array but got: string") ||
		strings.Contains(m, "cannot iterate over: string")
}

func sizeText(n int) string {
	if n >= 1<<20 {
		return fmt.Sprintf("%.1f MiB", float64(n)/(1<<20))
	}
	return fmt.Sprintf("%d KB", (n+1023)>>10)
}
