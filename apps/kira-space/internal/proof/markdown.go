package proof

import (
	"strings"
	"unicode/utf8"

	"github.com/yuin/goldmark/v2/ast"
	"github.com/yuin/goldmark/v2/extension"
	"github.com/yuin/goldmark/v2/parser"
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
	doc := parser.New(parser.WithExtensions(extension.NewTableParser())).Parse(src)
	var blocks []mermaidBlock
	var problem error
	_ = ast.Walk(doc, func(n ast.Node, entering bool) (ast.WalkStatus, error) {
		if !entering {
			return ast.WalkContinue, nil
		}
		fb, isCode := n.(*ast.CodeBlock)
		mermaid := isCode && isMermaid(fb, src)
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
			problem = invalid("data.text line %d: %s", lineAt(t, n.Pos()), msg)
			return ast.WalkStop, nil
		}
		if mermaid {
			blocks = append(blocks, mermaidBlock{line: lineAt(t, n.Pos()), src: fenceBody(fb, src)})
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

func isMermaid(fb *ast.CodeBlock, src []byte) bool {
	if fb.CodeBlockKind != ast.CodeBlockKindFenced {
		return false
	}
	lang, ok := fb.Language(src)
	return ok && lang == "mermaid"
}

func fenceBody(fb *ast.CodeBlock, src []byte) string {
	return fb.Value.Str(src)
}

// lineAt is the 1-based line of byte offset off in s.
func lineAt(s string, off int) int {
	return 1 + strings.Count(s[:max(0, min(off, len(s)))], "\n")
}
