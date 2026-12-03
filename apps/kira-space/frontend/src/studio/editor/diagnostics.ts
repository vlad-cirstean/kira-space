// Pure text in, diagnostics out; CodeMirrorHost.vue wraps it in @codemirror/lint, so callers never see an EditorView.
export interface ConsoleDiagnostic {
  from: number;
  to: number;
  severity: 'error' | 'warning';
  message: string;
}
