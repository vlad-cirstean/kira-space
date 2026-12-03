// Pure text in, diagnostics out: callers never see an EditorView.
// see an EditorView.
export interface ConsoleDiagnostic {
  from: number;
  to: number;
  severity: 'error' | 'warning';
  message: string;
}
