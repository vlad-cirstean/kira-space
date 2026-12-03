import { t } from '@theme/i18n';
import { copyOrReportError, copyOrReportErrorLazy } from '@workbench/behaviour/clipboard';
import { announceApp } from '@workbench/behaviour/liveRegion';
import type { MenuItem } from '@workbench/state/contextMenu';
import { prettyJson } from '../../beautify';
import { toPlainJson, toRelaxedText, toShellText } from '../shared/document/ejson';
import type { CopyFormat } from '../shared/slick/selectionCopy';
import { type CopyAllFormat, jsonArrayOf } from './copyAll';

// Menu builders for the console result grid, mirroring views/grid/menu.ts (builders in a plain
// module, the host only opens them) with the same item ids (copy, copy-with-header, copy-as-json,
// copy-rows, copy-rows-tsv, ...). A console result is read-only (no edit/delete/paste/duplicate)
// and has no "Copy as INSERT" (no addressable table name).

interface TabularMenuContext {
  onError: (message: string) => void;
  /** What the menu's selection copies as `format`; built lazily by the host, so building the menu
   *  never reads a cell. */
  copy: (format: CopyFormat) => string;
}

export interface TabularCellMenuContext extends TabularMenuContext {
  columnName: string;
}

// 'cell' row: Copy / Copy with header / Copy as JSON, as the data grid's cellMenu leads with.
export function tabularCellMenu(ctx: TabularCellMenuContext): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'copy',
      label: t('common.action.copy.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('tsv'), ctx.onError, () =>
          announceApp(t('studio.copy.cell.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-with-header',
      label: t('studio.copy.withHeader.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(`${ctx.columnName}\n${ctx.copy('tsv')}`, ctx.onError, () =>
          announceApp(t('studio.copy.withHeader.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-as-json',
      label: t('common.action.copyAsJson.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('json'), ctx.onError, () =>
          announceApp(t('common.copy.copiedJson.announce')),
        ),
    },
  ];
}

// 'range' row: Copy (TSV, as ⌘C) · Copy as CSV · Copy as JSON.
export function tabularRangeMenu(ctx: TabularMenuContext): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'copy',
      label: t('common.action.copy.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('tsv'), ctx.onError, () =>
          announceApp(t('studio.copy.selection.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-as-csv',
      label: t('studio.copy.asCsv.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('csv'), ctx.onError, () =>
          announceApp(t('studio.copy.csv.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-as-json',
      label: t('common.action.copyAsJson.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('json'), ctx.onError, () =>
          announceApp(t('common.copy.copiedJson.announce')),
        ),
    },
  ];
}

// 'row' row: Copy rows ▸ TSV/CSV/JSON. No INSERT: ad-hoc SQL has no addressable table.
export function tabularRowMenu(ctx: TabularMenuContext): MenuItem[] {
  return [
    {
      type: 'submenu',
      id: 'copy-rows',
      label: t('studio.copy.rows.label'),
      icon: 'copy',
      items: [
        {
          type: 'item',
          id: 'copy-rows-tsv',
          label: t('studio.copy.format.tsv.label'),
          run: () =>
            copyOrReportError(ctx.copy('tsv'), ctx.onError, () =>
              announceApp(t('studio.copy.tsv.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-rows-csv',
          label: t('studio.copy.format.csv.label'),
          run: () =>
            copyOrReportError(ctx.copy('csv'), ctx.onError, () =>
              announceApp(t('studio.copy.csv.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-rows-json',
          label: t('common.copyFormat.json.label'),
          run: () =>
            copyOrReportError(ctx.copy('json'), ctx.onError, () =>
              announceApp(t('common.copy.copiedJson.announce')),
            ),
        },
      ],
    },
  ];
}

export interface TabularColumnMenuContext extends TabularMenuContext {
  columnName: string;
}

// 'column' row: Copy column (the TSV ⌘C produces for the selected columns) and Copy column name.
export function tabularColumnMenu(ctx: TabularColumnMenuContext): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'copy-column',
      label: t('studio.copy.column.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(ctx.copy('tsv'), ctx.onError, () =>
          announceApp(t('studio.copy.column.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-column-name',
      label: t('studio.copy.columnName.label'),
      run: () =>
        copyOrReportError(ctx.columnName, ctx.onError, () =>
          announceApp(t('studio.copy.columnName.announce')),
        ),
    },
  ];
}

export interface RowJsonMenuContext {
  /** This row's own value, pre-formatted JSON text (a document's raw EJSON body, or a kv pair
   *  already run through JSON.stringify). */
  json: string;
  /** Every displayed row's JSON text in display order ("all" is what is on screen, an active
   *  find-filter's subset). A thunk so building the menu never pays for a whole-page decode only
   *  "Copy all as JSON" needs (as views/grid/menu.ts snapshotsThunk). */
  allJson: () => readonly string[];
  onError: (message: string) => void;
}

// Row menu of the key-value result branch (a Redis pair has no shell/EJSON format; the submenu
// below is Mongo-only): "Copy as JSON" and "Copy all as JSON". Both use copyOrReportError because a
// clipboard write can be rejected and ContextMenu.vue's `@click` never awaits `run()`.
export function rowAsJsonMenu(ctx: RowJsonMenuContext): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'copy-as-json',
      label: t('common.action.copyAsJson.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(prettyJson(ctx.json), ctx.onError, () =>
          announceApp(t('common.copy.copiedJson.announce')),
        ),
    },
    {
      type: 'item',
      id: 'copy-all-as-json',
      label: t('studio.copy.allAsJson.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(jsonArrayOf(ctx.allJson().map(prettyJson)), ctx.onError, () =>
          announceApp(t('studio.copy.allAsJson.announce')),
        ),
    },
  ];
}

export interface MongoDocumentRowMenuContext {
  /** This row's own canonical extended-JSON body, unparsed -- toShellText/toRelaxedText each do
   *  their own parse. */
  body: string;
  /** Every displayed row in one copy format, a thunk like `RowJsonMenuContext.allJson`: bodies are
   *  read only when invoked, and encoded off the main thread for a large page. */
  allText: (format: CopyAllFormat) => Promise<string>;
  onError: (message: string) => void;
}

// Row menu of the Mongo document result: two format submenus (like tabularRowMenu above). Leaf ids
// `copy-as-json`/`copy-all-as-json` stay so specs keep passing.
//
// Plain JSON is listed first in each submenu and `ejson.ts` `toPlainJson` strips every `$`-prefixed
// wrapper. Canonical/Relaxed Extended JSON keep `$oid` wrapped (autocomplete.spec.ts locks in
// Canonical's mongoimport/mongosh round-trip and Relaxed's "no relaxed variant for ObjectId");
// Shell mode is mongosh syntax, not JSON.
export function mongoDocumentRowMenu(ctx: MongoDocumentRowMenuContext): MenuItem[] {
  return [
    {
      type: 'submenu',
      id: 'copy-document-submenu',
      label: t('studio.copy.document.label'),
      icon: 'copy',
      items: [
        {
          type: 'item',
          id: 'copy-plain-json',
          label: t('studio.copy.plainJson.label'),
          run: () =>
            copyOrReportError(toPlainJson(ctx.body), ctx.onError, () =>
              announceApp(t('studio.copy.plainJson.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-document',
          label: t('studio.copy.shellMode.label'),
          run: () =>
            copyOrReportError(toShellText(ctx.body), ctx.onError, () =>
              announceApp(t('studio.copy.shellMode.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-as-json',
          label: t('studio.copy.canonicalJson.label'),
          run: () =>
            copyOrReportError(prettyJson(ctx.body), ctx.onError, () =>
              announceApp(t('studio.copy.canonicalJson.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-relaxed-json',
          label: t('studio.copy.relaxedJson.label'),
          run: () =>
            copyOrReportError(toRelaxedText(ctx.body), ctx.onError, () =>
              announceApp(t('studio.copy.relaxedJson.announce')),
            ),
        },
      ],
    },
    {
      type: 'submenu',
      id: 'copy-all-submenu',
      label: t('common.action.copyAll.label'),
      icon: 'copy',
      items: [
        {
          type: 'item',
          id: 'copy-all-plain-json',
          label: t('studio.copy.plainJson.label'),
          run: () =>
            copyOrReportErrorLazy(ctx.allText('plain'), ctx.onError, () =>
              announceApp(t('studio.copy.plainJson.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-all-shell',
          label: t('studio.copy.shellMode.label'),
          // "All" is documents joined by '\n', one compact literal per line: not a JSON array and
          // not multi-line indented, which is what pasting N mongosh literals into a shell wants.
          run: () =>
            copyOrReportErrorLazy(ctx.allText('shell'), ctx.onError, () =>
              announceApp(t('studio.copy.shellMode.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-all-as-json',
          label: t('studio.copy.canonicalJson.label'),
          run: () =>
            copyOrReportErrorLazy(ctx.allText('canonical'), ctx.onError, () =>
              announceApp(t('studio.copy.canonicalJson.announce')),
            ),
        },
        {
          type: 'item',
          id: 'copy-all-relaxed-json',
          label: t('studio.copy.relaxedJson.label'),
          run: () =>
            copyOrReportErrorLazy(ctx.allText('relaxed'), ctx.onError, () =>
              announceApp(t('studio.copy.relaxedJson.announce')),
            ),
        },
      ],
    },
  ];
}
