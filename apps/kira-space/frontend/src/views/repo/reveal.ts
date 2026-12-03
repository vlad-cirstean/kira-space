import { editorForTab } from './editors';

// Pending reveal per tab: RepoFileView.vue applies `revealLine` on mount only. Carries a column,
// which persisted state omits.
export interface RevealRequest {
  line: number;
  column?: number;
  endColumn?: number;
}

const pending = new Map<string, RevealRequest>();

/**
 * Applies `req` at once when the tab's editor is live; otherwise stores it for `consumeReveal` on
 * next mount.
 */
export function requestReveal(tabId: string, req: RevealRequest): void {
  const editor = editorForTab(tabId);
  if (!editor) {
    pending.set(tabId, req);
    return;
  }
  applyReveal(editor, req);
}

/**
 * Mount hook: takes and clears the tab's pending reveal, preferred over persisted
 * `state.revealLine`.
 */
export function consumeReveal(tabId: string): RevealRequest | null {
  const req = pending.get(tabId) ?? null;
  if (req) pending.delete(tabId);
  return req;
}

/**
 * Initial position: the pending reveal wins over the persisted line, which applies only when the
 * editor was not restored from a cached model.
 */
export function applyMountReveal(
  editor: import('monaco-editor').editor.IStandaloneCodeEditor,
  pendingReveal: RevealRequest | null,
  restored: boolean,
  revealLine: number | null,
): void {
  if (pendingReveal) {
    if (pendingReveal.column === undefined) {
      editor.revealLineInCenter(pendingReveal.line);
      editor.setPosition({ lineNumber: pendingReveal.line, column: 1 });
    } else {
      const range = {
        startLineNumber: pendingReveal.line,
        startColumn: pendingReveal.column,
        endLineNumber: pendingReveal.line,
        endColumn: pendingReveal.endColumn ?? pendingReveal.column,
      };
      editor.setSelection(range);
      editor.revealRangeInCenter(range);
    }
  } else if (!restored && revealLine !== null) {
    editor.revealLineInCenter(revealLine);
    editor.setPosition({ lineNumber: revealLine, column: 1 });
  }
}

function applyReveal(
  editor: import('monaco-editor').editor.IStandaloneCodeEditor,
  req: RevealRequest,
): void {
  if (req.column === undefined) {
    editor.revealLineInCenter(req.line);
    editor.setPosition({ lineNumber: req.line, column: 1 });
    return;
  }
  const range = {
    startLineNumber: req.line,
    startColumn: req.column,
    endLineNumber: req.line,
    endColumn: req.endColumn ?? req.column,
  };
  editor.setSelection(range);
  editor.revealRangeInCenterIfOutsideViewport(range);
}
