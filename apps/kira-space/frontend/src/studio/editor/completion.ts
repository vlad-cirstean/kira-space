// Completion shapes of MonacoHost.vue's `completionSources` prop: pure data in and out, replacing
// `@codemirror/autocomplete` types. Sources are synchronous, so porting is type-only.

/** The six kinds our sources produce, mapped to Monaco `CompletionItemKind` in MonacoHost.vue. */
export type EditorCompletionKind =
  | 'variable'
  | 'method'
  | 'function'
  | 'class'
  | 'keyword'
  | 'property';

export interface EditorCompletion {
  label: string;
  /** Inserted text when it differs from `label` (a quoted identifier). */
  insert?: string;
  detail?: string;
  type?: EditorCompletionKind;
  /** Higher sorts first among equal matches (PK columns first); becomes a `sortText` prefix. */
  boost?: number;
  /** Snippet body with `$0` as final cursor stop; sets `insertTextRules: InsertAsSnippet`. */
  snippet?: string;
}

export interface EditorCompletionResult {
  /** Offset where the replacement starts; it replaces `[from, ctx.offset)`. */
  from: number;
  options: readonly EditorCompletion[];
  /** Partial list: Monaco asks again as the word grows. */
  incomplete?: boolean;
}

interface EditorCompletionContext {
  doc: string;
  offset: number;
  explicit: boolean;
}

/**
 * Text and cursor offset in, replacement range and options out (`null` for none). `explicit`
 * (Ctrl+Space) is unused; kept to avoid a signature change.
 */
export type EditorCompletionSource = (
  ctx: EditorCompletionContext,
) => EditorCompletionResult | null;
