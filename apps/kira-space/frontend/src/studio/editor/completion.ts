// Completion shapes of MonacoHost.vue's `completionSources` prop: pure data in, pure data out.
// Replaces `@codemirror/autocomplete` types at this seam; every source is a synchronous lookup, so porting is type-only.

/** The six kinds our sources produce, mapped to Monaco `CompletionItemKind` at the MonacoHost.vue boundary. */
export type EditorCompletionKind =
  | 'variable'
  | 'method'
  | 'function'
  | 'class'
  | 'keyword'
  | 'property';

export interface EditorCompletion {
  label: string;
  /** Inserted text when it differs from `label` (a quoted identifier); defaults to `label`. */
  insert?: string;
  detail?: string;
  type?: EditorCompletionKind;
  /** Higher sorts first among equal matches (PK columns first); mapped to a `sortText` prefix at the Monaco boundary. */
  boost?: number;
  /** Snippet body with `$0` as the final cursor stop; sets `insertTextRules: InsertAsSnippet` at the Monaco boundary. */
  snippet?: string;
}

export interface EditorCompletionResult {
  /** Offset where the replacement starts; it replaces `[from, ctx.offset)`. */
  from: number;
  options: readonly EditorCompletion[];
  /** The list is partial: Monaco asks the source again as the word grows. */
  incomplete?: boolean;
}

interface EditorCompletionContext {
  doc: string;
  offset: number;
  explicit: boolean;
}

/** Pure text + cursor offset in, replacement range and options out (`null` for none).
 * `explicit` (Ctrl+Space) is ignored by every current source; kept so a future one can tell without a signature change. */
export type EditorCompletionSource = (
  ctx: EditorCompletionContext,
) => EditorCompletionResult | null;
