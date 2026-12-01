package execcmd

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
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
	code, err := gojq.Compile(q)
	if err != nil {
		return nil, fmt.Errorf("select is not valid jq: %w", err)
	}
	return code, nil
}

// RunValues runs code on input under a 2 s timeout and returns every output. Output over SelectOutputMax JSON
// bytes is an error.
func RunValues(ctx context.Context, code *gojq.Code, input any) ([]any, error) {
	ctx, cancel := context.WithTimeout(ctx, selectTimeout)
	defer cancel()
	var outs []any
	size := 0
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
			case errors.Is(err, context.DeadlineExceeded):
				return nil, fmt.Errorf("select ran over %s", selectTimeout)
			}
			return nil, err
		}
		b, err := json.Marshal(v)
		if err != nil {
			return nil, fmt.Errorf("select output is not JSON: %w", err)
		}
		if size += len(b); size > SelectOutputMax {
			return nil, fmt.Errorf("select output over %d KiB; narrow the filter", SelectOutputMax>>10)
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
	res := SelectResult{Select: SelectInfo{Mode: mode, InputBytes: len(body), Truncated: truncated}}
	out, err := RunSelect(ctx, code, input)
	if err != nil {
		if res.Select.Mode == "text" && textShapeError(err) {
			return res, fmt.Errorf("%w. %s", err, textHint)
		}
		return res, err
	}
	res.Output = out
	res.Note = fmt.Sprintf("filter ran on %s, %s", res.Select.Mode, sizeText(len(body)))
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
