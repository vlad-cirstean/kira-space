// Package execcmd reduces an agent shell command to known commands; it never evaluates a shell and
// refuses non-literal argv.
package execcmd

import (
	"fmt"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"mvdan.cc/sh/v3/syntax"
)

// Refusal is a typed refusal: reduction refusals (Escapable false) cannot be bypassed by
// outsideSubset, grammar ones can.
type Refusal struct {
	Code      string
	Msg       string
	Binary    string
	Form      string // what an escapable refusal quotes: grammar or verbs
	Escapable bool
}

func reduce(code, format string, a ...any) *Refusal {
	return &Refusal{Code: code, Msg: fmt.Sprintf(format, a...)}
}

// Redirect is a file redirect to a path inside the worktree (absolute, symlinks resolved).
type Redirect struct {
	Op   string // ">", ">>"
	Path string
	As   string // the path as written, shown on the card
	Root string // symlink-resolved worktree root at parse
	Rel  string // Path relative to Root, slash form; the write goes through Root, refusing symlinks
}

// Cmd is one command: literal argv plus redirects.
type Cmd struct {
	Argv      []string
	Redirects []Redirect
}

// Script is one command: Stages holds one stage of one command (pipes, && and ; never parse).
type Script struct {
	Stages [][]Cmd
}

// forbiddenCmds run or evaluate other commands, so argv[0] cannot be one of them.
var forbiddenCmds = map[string]bool{
	"eval": true, "source": true, ".": true, "exec": true, "command": true, "builtin": true,
	"env": true, "sudo": true, "xargs": true, "sh": true, "bash": true, "zsh": true, "nohup": true,
	"time": true, "trap": true,
}

// Parse reduces src to a Script. worktree bounds file redirects; empty refuses every redirect.
func Parse(src, worktree string) (Script, error) {
	f, err := syntax.NewParser(syntax.Variant(syntax.LangPOSIX)).Parse(strings.NewReader(src), "")
	if err != nil {
		return Script{}, reduce("syntax", "exec refused: shell syntax error: %v", err)
	}
	if len(f.Stmts) == 0 {
		return Script{}, reduce("empty", "exec refused: empty command")
	}
	if len(f.Stmts) > 1 {
		return Script{}, reduce("shell", errShell)
	}
	w := &walker{worktree: worktree}
	cmd, err := w.stmt(f.Stmts[0])
	if err != nil {
		return Script{}, err
	}
	return Script{Stages: [][]Cmd{{cmd}}}, nil
}

const errShell = "exec refused: no pipes, && or ;: run one command and filter its output with select"

type walker struct {
	worktree string
}

func (w *walker) stmt(s *syntax.Stmt) (Cmd, error) {
	if s.Background {
		return Cmd{}, reduce("background", "exec refused: background jobs (&) are not allowed")
	}
	if s.Coprocess {
		return Cmd{}, reduce("compound", "exec refused: coproc is not allowed")
	}
	if s.Negated {
		return Cmd{}, reduce("compound", "exec refused: negation (!) is not allowed")
	}
	switch c := s.Cmd.(type) {
	case *syntax.BinaryCmd:
		return Cmd{}, reduce("shell", errShell)
	case *syntax.CallExpr:
		return w.call(c, s.Redirs)
	case *syntax.Subshell:
		return Cmd{}, reduce("subshell", "exec refused: subshells are not allowed")
	case *syntax.Block:
		return Cmd{}, reduce("block", "exec refused: command groups are not allowed")
	case *syntax.FuncDecl:
		return Cmd{}, reduce("compound", "exec refused: function definitions are not allowed")
	case nil:
		return Cmd{}, reduce("empty", "exec refused: empty command")
	default:
		return Cmd{}, reduce("compound", "exec refused: shell control flow and builtins are not allowed")
	}
}

func (w *walker) call(c *syntax.CallExpr, redirs []*syntax.Redirect) (Cmd, error) {
	if len(c.Assigns) > 0 {
		return Cmd{}, reduce("assign", "exec refused: variable assignments are not allowed")
	}
	if len(c.Args) == 0 {
		return Cmd{}, reduce("empty", "exec refused: empty command")
	}
	var cmd Cmd
	for _, a := range c.Args {
		s, err := word(a)
		if err != nil {
			return Cmd{}, err
		}
		cmd.Argv = append(cmd.Argv, s)
	}
	if forbiddenCmds[cmd.Argv[0]] {
		return Cmd{}, reduce("forbidden_cmd", "exec refused: %q runs other commands and is not allowed", cmd.Argv[0])
	}
	if len(redirs) > 1 {
		return Cmd{}, reduce("redirect_count", "exec refused: only one > or >> redirect is allowed, since a command has one stdout. Keep one redirect")
	}
	for _, r := range redirs {
		rd, err := w.redirect(r)
		if err != nil {
			return Cmd{}, err
		}
		cmd.Redirects = append(cmd.Redirects, rd)
	}
	return cmd, nil
}

func (w *walker) redirect(r *syntax.Redirect) (Redirect, error) {
	var op string
	switch r.Op {
	case syntax.RdrOut:
		op = ">"
	case syntax.AppOut:
		op = ">>"
	case syntax.RdrIn:
		return Redirect{}, reduce("redirect_kind", "exec refused: < is not part of the grammar: no command reads stdin")
	case syntax.Hdoc, syntax.DashHdoc, syntax.WordHdoc:
		return Redirect{}, reduce("heredoc", "exec refused: here-documents and here-strings are not allowed")
	default:
		return Redirect{}, reduce("redirect_kind", "exec refused: only > and >> redirects to files are allowed")
	}
	if r.N != nil {
		return Redirect{}, reduce("redirect_kind", "exec refused: file-descriptor redirects are not allowed")
	}
	p, err := word(r.Word)
	if err != nil {
		return Redirect{}, err
	}
	abs, ierr := InsideWorktree(w.worktree, p)
	if ierr != nil {
		return Redirect{}, reduce("redirect_outside", "exec refused: redirect %s %q: %v", op, p, ierr)
	}
	if inGitDir(w.worktree, abs) {
		return Redirect{}, reduce("redirect_git", "exec refused: redirect %s %q lands in .git, which git and Kira own. Redirect to a file outside any .git folder", op, p)
	}
	root, err := fileservice.Host().Resolve(w.worktree)
	if err != nil {
		return Redirect{}, reduce("redirect_outside", "exec refused: redirect %s %q: worktree unreadable", op, p)
	}
	rel, err := filepath.Rel(root, abs)
	if err != nil {
		return Redirect{}, reduce("redirect_outside", "exec refused: redirect %s %q: path is outside the worktree", op, p)
	}
	return Redirect{Op: op, Path: abs, As: p, Root: root, Rel: filepath.ToSlash(rel)}, nil
}

// inGitDir says abs has a .git component, where writes escape the sandbox.
func inGitDir(worktree, abs string) bool {
	root, err := fileservice.Host().Resolve(worktree)
	if err != nil {
		return true
	}
	rel, err := filepath.Rel(root, abs)
	if err != nil {
		return true
	}
	return slices.ContainsFunc(strings.Split(filepath.ToSlash(rel), "/"), func(c string) bool { return strings.EqualFold(c, ".git") })
}

// InsideWorktree resolves p inside worktree to a symlink-resolved absolute path, else errors; empty
// worktree refuses.
func InsideWorktree(worktree, p string) (string, error) {
	if worktree == "" {
		return "", fmt.Errorf("no worktree, file paths are not allowed")
	}
	root, err := fileservice.Host().Resolve(worktree)
	if err != nil {
		return "", fmt.Errorf("worktree unreadable")
	}
	abs := p
	if !filepath.IsAbs(abs) {
		abs = filepath.Join(root, abs)
	}
	abs = filepath.Clean(abs)
	resolved := resolveExisting(abs)
	rel, err := filepath.Rel(root, resolved)
	if err != nil || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return "", fmt.Errorf("path is outside the worktree")
	}
	return resolved, nil
}

// resolveExisting resolves symlinks of the longest existing prefix of p and re-appends the rest.
func resolveExisting(p string) string {
	var tail []string
	cur := p
	for {
		if r, err := fileservice.Host().Resolve(cur); err == nil {
			for i := len(tail) - 1; i >= 0; i-- {
				r = filepath.Join(r, tail[i])
			}
			return r
		}
		parent := filepath.Dir(cur)
		if parent == cur {
			return p
		}
		tail = append(tail, filepath.Base(cur))
		cur = parent
	}
}

// word reduces one shell word to its literal text; any expansion is refused.
func word(w *syntax.Word) (string, error) {
	var b strings.Builder
	for i, part := range w.Parts {
		switch p := part.(type) {
		case *syntax.Lit:
			s, err := unquotedLit(p.Value, i == 0)
			if err != nil {
				return "", err
			}
			b.WriteString(s)
		case *syntax.SglQuoted:
			if p.Dollar {
				return "", reduce("param_exp", "exec refused: $'...' quoting is not allowed")
			}
			b.WriteString(p.Value)
		case *syntax.DblQuoted:
			if p.Dollar {
				return "", reduce("param_exp", "exec refused: $\"...\" quoting is not allowed")
			}
			for _, dp := range p.Parts {
				l, ok := dp.(*syntax.Lit)
				if !ok {
					return "", expansionRefusal(dp)
				}
				b.WriteString(dblLit(l.Value))
			}
		default:
			return "", expansionRefusal(part)
		}
	}
	return b.String(), nil
}

func expansionRefusal(p syntax.WordPart) *Refusal {
	switch p.(type) {
	case *syntax.CmdSubst:
		return reduce("cmd_subst", "exec refused: command substitution is not allowed")
	case *syntax.ProcSubst:
		return reduce("proc_subst", "exec refused: process substitution is not allowed")
	case *syntax.ArithmExp:
		return reduce("arith", "exec refused: arithmetic expansion is not allowed")
	case *syntax.ParamExp:
		return reduce("param_exp", "exec refused: variable expansion is not allowed; write the value literally")
	case *syntax.ExtGlob:
		return reduce("glob", "exec refused: glob patterns are not allowed")
	default:
		return reduce("brace", "exec refused: brace expansion is not allowed")
	}
}

// unquotedLit unescapes a bare literal; globs, tilde and brace lists are refused.
func unquotedLit(v string, first bool) (string, error) {
	if first && strings.HasPrefix(v, "~") {
		return "", reduce("tilde", "exec refused: tilde expansion is not allowed; write the path in full")
	}
	var b strings.Builder
	for i := 0; i < len(v); i++ {
		c := v[i]
		switch c {
		case '\\':
			if i+1 < len(v) {
				i++
				b.WriteByte(v[i])
			}
		case '*', '?', '[':
			return "", reduce("glob", "exec refused: glob patterns are not allowed; quote the character or list names")
		default:
			b.WriteByte(c)
		}
	}
	s := b.String()
	if open := strings.IndexByte(v, '{'); open >= 0 {
		if end := strings.IndexByte(v[open:], '}'); end > 0 {
			inner := v[open : open+end]
			if strings.Contains(inner, ",") || strings.Contains(inner, "..") {
				return "", reduce("brace", "exec refused: brace expansion is not allowed")
			}
		}
	}
	return s, nil
}

// dblLit unescapes a double-quoted literal: backslash only escapes $ ` " \ and newline.
func dblLit(v string) string {
	var b strings.Builder
	for i := 0; i < len(v); i++ {
		if v[i] == '\\' && i+1 < len(v) && strings.IndexByte("$`\"\\\n", v[i+1]) >= 0 {
			i++
		}
		b.WriteByte(v[i])
	}
	return b.String()
}
