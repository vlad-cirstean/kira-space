import { wrapSelectionOnType } from '@theme/wrapSelection';
import type {
  Column,
  Editor,
  EditorArguments,
  EditorValidationResult,
  GridOption,
} from 'slickgrid';
import type { RowHandle } from './dataSource';

// One-row `<textarea>`: a text `<input>` strips line breaks on paste. SlickGrid constructs editors with only `EditorArguments`,
// so SlickGridHost.vue binds `editorCtx`, a reassigned plain object like `formatterCtx` (no Vue reactivity on this synchronous path).
export interface EditorContext {
  readValue: (row: number, columnName: string) => { text: string; isNull: boolean };
  /** Stages the serialized buffer verbatim; never writes the grid's `item`/page (see `applyValue`). */
  commit: (row: number, columnName: string, value: string) => void;
}

export const editorCtx: EditorContext = {
  readValue: () => ({ text: '', isNull: true }),
  commit: () => {},
};

function blockModifiedEnter(e: KeyboardEvent): void {
  if (e.key === 'Enter' && (e.shiftKey || e.altKey)) e.preventDefault();
}

// SlickGrid's CellSelectionModel treats Ctrl/Shift plus A, arrows, Home/End or Page keys as range extension and ends the edit; here they select text.
const TEXT_SELECTION_KEYS = new Set([
  'a',
  'A',
  'ArrowLeft',
  'ArrowRight',
  'ArrowUp',
  'ArrowDown',
  'Home',
  'End',
  'PageUp',
  'PageDown',
]);

function keepTextSelection(e: KeyboardEvent): void {
  if ((e.ctrlKey || e.shiftKey || e.metaKey) && TEXT_SELECTION_KEYS.has(e.key)) e.stopPropagation();
}

// Matches slick.editors.ts's generic defaults: `Column<T>.field` cannot widen (see KiraColumn in SlickGridHost.vue).
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
type AnyData = any;

/** slick.grid.ts never calls `.init()` on a constructed editor, so the DOM is built in the constructor; `init` only satisfies `Editor`. */
export class KiraCellEditor<
  TData = AnyData,
  C extends Column<TData> = Column<TData>,
  O extends GridOption<C> = GridOption<C>,
> implements Editor
{
  private readonly args: EditorArguments<TData, C, O>;
  private readonly input: HTMLTextAreaElement;
  private loaded = '';

  constructor(args: EditorArguments<TData, C, O>) {
    this.args = args;
    this.input = document.createElement('textarea');
    this.input.rows = 1;
    this.input.className = 'cell-input';
    this.input.dataset.testid = 'grid-cell-input';
    // The input sits inside the grid's keydown container (`enableCellNavigation` owns Enter-to-commit/Escape-to-cancel).
    this.input.addEventListener('keydown', wrapSelectionOnType);
    this.input.addEventListener('keydown', blockModifiedEnter);
    this.input.addEventListener('keydown', keepTextSelection);
    args.container.appendChild(this.input);
    this.input.focus();
    this.input.select();
  }

  init(): void {
    // SlickGrid never calls this; present only to satisfy `Editor`.
  }

  loadValue(item: RowHandle): void {
    const name = String(this.args.column.field);
    const dc = editorCtx.readValue(item.row, name);
    this.loaded = dc.isNull ? '' : dc.text;
    this.input.value = this.loaded;
    this.input.focus();
    this.input.select();
  }

  serializeValue(): string {
    return this.input.value;
  }

  /** Never write to `item`: `RowHandle` is frozen and the page carries a tripwire. Use `this.args.item` (captured at construction):
   * `updateRow`/`updateItem` between open and commit can hand back a different reference. */
  applyValue(_item: unknown, state: string): void {
    const name = String(this.args.column.field);
    const row = (this.args.item as RowHandle).row;
    editorCtx.commit(row, name, state);
  }

  isValueChanged(): boolean {
    return this.input.value !== this.loaded;
  }

  // No client-side validation: the server owns constraints; the editor expresses text only (a retype, never "set to NULL").
  validate(): EditorValidationResult {
    return { valid: true, msg: null };
  }

  focus(): void {
    this.input.focus();
  }

  destroy(): void {
    this.input.removeEventListener('keydown', wrapSelectionOnType);
    this.input.removeEventListener('keydown', blockModifiedEnter);
    this.input.removeEventListener('keydown', keepTextSelection);
    this.input.remove();
  }
}
