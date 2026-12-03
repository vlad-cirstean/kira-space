package proof

import (
	"strings"
	"unicode/utf8"

	"github.com/yuin/goldmark"
	"github.com/yuin/goldmark/ast"
	"github.com/yuin/goldmark/extension"
	"github.com/yuin/goldmark/text"
)

// Markdown limits. The window lays the text out, so these bound its cost.
const (
	maxMarkdownBytes = 60_000
	maxMarkdownLines = 2_000
	maxMermaidBlocks = 8
)

type markdownIn struct {
	Text *string `json:"text"`
}

type markdownPayload struct {
	Text string `json:"text"`
}

type mermaidBlock struct {
	line int
	src  string
}

// checkMarkdown validates a markdown step: CommonMark plus GFM tables, mermaid fences at the left
// margin, and none of raw HTML, images or links (the window shows none of them).
func checkMarkdown(data []byte) (any, error) {
	var in markdownIn
	if err := decodeStrict(data, &in); err != nil {
		return nil, err
	}
	if in.Text == nil {
		return nil, invalid("data.text is required")
	}
	t := *in.Text
	if !utf8.ValidString(t) {
		return nil, invalid("data.text must be valid UTF-8")
	}
	t = strings.TrimRight(strings.NewReplacer("\r\n", "\n", "\r", "\n").Replace(t), " \t\n")
	if len(t) < 1 || len(t) > maxMarkdownBytes {
		return nil, invalid("data.text must be 1-%d bytes", maxMarkdownBytes)
	}
	if n := strings.Count(t, "\n") + 1; n > maxMarkdownLines {
		return nil, invalid("data.text holds %d lines; the limit is %d", n, maxMarkdownLines)
	}
	for i, r := range t {
		if r < 0x20 && r != '\n' && r != '\t' || r == 0x7f {
			return nil, invalid("data.text line %d: control characters are not allowed", lineAt(t, i))
		}
	}
	src := []byte(t)
	doc := goldmark.New(goldmark.WithExtensions(extension.Table)).Parser().Parse(text.NewReader(src))
	var blocks []mermaidBlock
	var problem error
	_ = ast.Walk(doc, func(n ast.Node, entering bool) (ast.WalkStatus, error) {
		if !entering {
			return ast.WalkContinue, nil
		}
		fb, isFence := n.(*ast.FencedCodeBlock)
		mermaid := isFence && isMermaid(fb, src)
		msg := ""
		switch {
		case isHTML(n):
			msg = "raw HTML is not shown; write it as text or code"
		case n.Kind() == ast.KindImage:
			msg = "images are not shown in markdown; put a screenshot in an image step"
		case n.Kind() == ast.KindLink || n.Kind() == ast.KindAutoLink:
			msg = "links are not shown; write the URL as code"
		case mermaid && n.Parent().Kind() != ast.KindDocument:
			msg = "a mermaid block must start at the left margin, outside lists and quotes"
		}
		if msg != "" {
			problem = invalid("data.text line %d: %s", lineAt(t, nodeOffset(n)), msg)
			return ast.WalkStop, nil
		}
		if mermaid {
			blocks = append(blocks, mermaidBlock{line: lineAt(t, nodeOffset(n)), src: fenceBody(fb, src)})
		}
		return ast.WalkContinue, nil
	})
	if problem != nil {
		return nil, problem
	}
	if len(blocks) > maxMermaidBlocks {
		return nil, invalid("data.text holds %d mermaid blocks; the limit is %d", len(blocks), maxMermaidBlocks)
	}
	for i, b := range blocks {
		if err := checkMermaid(strings.TrimRight(b.src, " \t\n")); err != nil {
			return nil, invalid("data.text line %d: mermaid block %d: %s", b.line, i+1, err.Error())
		}
	}
	return markdownPayload{Text: t}, nil
}

func isHTML(n ast.Node) bool {
	return n.Kind() == ast.KindHTMLBlock || n.Kind() == ast.KindRawHTML
}

func isMermaid(fb *ast.FencedCodeBlock, src []byte) bool {
	if fb.Info == nil {
		return false
	}
	f := strings.Fields(string(fb.Info.Value(src)))
	return len(f) > 0 && f[0] == "mermaid"
}

func fenceBody(fb *ast.FencedCodeBlock, src []byte) string {
	var sb strings.Builder
	ls := fb.Lines()
	for i := 0; i < ls.Len(); i++ {
		s := ls.At(i)
		sb.Write(s.Value(src))
	}
	return sb.String()
}

// lineAt is the 1-based line of byte offset off in s.
func lineAt(s string, off int) int {
	return 1 + strings.Count(s[:max(0, min(off, len(s)))], "\n")
}

// nodeOffset is a byte offset on the node's source line. Goldmark keeps no position on some inline
// nodes (autolinks), so those fall back to a neighbouring text, then the enclosing block.
func nodeOffset(n ast.Node) int {
	if fb, ok := n.(*ast.FencedCodeBlock); ok && fb.Info != nil {
		return fb.Info.Segment.Start
	}
	if raw, ok := n.(*ast.RawHTML); ok && raw.Segments.Len() > 0 {
		return raw.Segments.At(0).Start
	}
	if n.Type() == ast.TypeBlock {
		if ls := n.Lines(); ls != nil && ls.Len() > 0 {
			return ls.At(0).Start
		}
	}
	for c := n.FirstChild(); c != nil; c = c.NextSibling() {
		if t, ok := c.(*ast.Text); ok {
			return t.Segment.Start
		}
	}
	for s := n.PreviousSibling(); s != nil; s = s.PreviousSibling() {
		if t, ok := s.(*ast.Text); ok {
			return t.Segment.Stop
		}
	}
	for s := n.NextSibling(); s != nil; s = s.NextSibling() {
		if t, ok := s.(*ast.Text); ok {
			return t.Segment.Start
		}
	}
	if p := n.Parent(); p != nil {
		return nodeOffset(p)
	}
	return 0
}
