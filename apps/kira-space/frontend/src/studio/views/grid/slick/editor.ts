import { wrapSelectionOnType } from '@theme/wrapSelection';
import type {
  Column,
  Editor,
  EditorArguments,
  EditorValidationResult,
  GridOption,
} from 'slickgrid';
import type { RowHandle } from './dataSource';

// One-row `<textarea>`: a text `<input>` strips line breaks on paste. SlickGrid constructs editors
// with only `EditorArguments`, so SlickGridHost.vue binds `editorCtx`, a reassigned plain object.
export interface EditorContext {
  readValue: (row: number, columnName: string) => { text: string; isNull: boolean };
  commit: (row: number, columnName: string, value: string) => void;
}

export const editorCtx: EditorContext = {
  readValue: () => ({ text: '', isNull: true }),
  commit: () => {},
};

function blockModifiedEnter(e: KeyboardEvent): void {
  if (e.key === 'Enter' && (e.shiftKey || e.altKey)) e.preventDefault();
}

// SlickGrid's CellSelectionModel treats Ctrl/Shift plus A, arrows, Home/End, Page keys as range
// extension and ends the edit; here they select text.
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

// Generic defaults as SlickGrid's stock editors: `Column<T>.field` cannot widen.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
type AnyData = any;

/**
 * SlickGrid never calls `.init()`, so the DOM is built in the constructor; `init` only
 * satisfies `Editor`.
 */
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
    this.input.addEventListener('keydown', wrapSelectionOnType);
    this.input.addEventListener('keydown', blockModifiedEnter);
    this.input.addEventListener('keydown', keepTextSelection);
    args.container.appendChild(this.input);
    this.input.focus();
    this.input.select();
  }

  init(): void {
    // SlickGrid never calls this.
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

  /**
   * Never write `item`: `RowHandle` is frozen. Use `this.args.item` (captured at construction):
   * `updateRow` between open and commit can hand back another reference.
   */
  applyValue(_item: unknown, state: string): void {
    const name = String(this.args.column.field);
    const row = (this.args.item as RowHandle).row;
    editorCtx.commit(row, name, state);
  }

  isValueChanged(): boolean {
    return this.input.value !== this.loaded;
  }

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
