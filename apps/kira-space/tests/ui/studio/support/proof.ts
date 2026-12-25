import type { ProofViewStateEntry } from '@shared/domain/proof';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { part } from '@workbench/testing/ui/driver/parts';
import { webPage } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { adeFixture } from '../../support/adeV2';
import { contract } from '../../support/contract';
import { IPC } from '../../support/ipcChannels';

// Snapshots for the proof window, with ids filled in; it boots from `?window=proof-1`.

export const SESSION_ID = 'session-1';
export const TASK_ID = 'task-1';

// biome-ignore lint/suspicious/noExplicitAny: Go-written fixtures have no static shape
type Json = Record<string, any>;

/** The window's target and the board it names its task from, one without tasks. */
export const proofBoot = (target: Json = { sessionId: SESSION_ID }): ControlSnapshot[] => [
  { channel: IPC.proofWindowTarget, response: target },
  {
    channel: IPC.adeTaskBoard,
    response: { ...adeFixture<Json>('board'), tasks: [], branches: [] },
  },
];

const fixture = (
  name: 'proof' | 'proof-explained' | 'proof-markdown' | 'proof-image' | 'proof-stale',
  key: string,
): Json => contract(name, key) as Json;

export const shotFolder = (): Json => {
  const folder = fixture('proof', 'ProofService.OpenShotFolder');
  return { ...folder, id: 'shot_test', path: String(folder.path).replace('<home>', '/Users/test') };
};

export const shotLocation = (custom = false): Json => {
  const base = fixture('proof', 'ProofService.ShotLocation');
  if (!custom) return { ...base, path: String(base.path).replace('<home>', '/Users/test') };
  return { ...base, custom: true, path: '/Users/test/Shots' };
};

/** Height in pixels from a PNG's IHDR chunk (bytes 20-24), given its base64. */
export function pngHeight(b64: string): number {
  const bytes = Buffer.from(b64.slice(0, 44), 'base64');
  return bytes.readUInt32BE(20);
}

/**
 * JPEG height from the SOF0/SOF2 marker of a base64 image; walks segments so an APP thumbnail is
 * never mistaken for the frame.
 */
export function jpegHeight(jpegBase64: string): number {
  const bytes = Buffer.from(jpegBase64, 'base64');
  let at = 2;
  while (at + 9 < bytes.length) {
    if (bytes[at] !== 0xff) throw new Error(`jpegHeight: no marker at ${at}`);
    const marker = bytes[at + 1];
    if (marker === 0xc0 || marker === 0xc2) return bytes.readUInt16BE(at + 5);
    at += 2 + bytes.readUInt16BE(at + 2);
  }
  throw new Error('jpegHeight: no SOF marker');
}

export const CLOSED_AT = Date.UTC(2026, 0, 2, 3, 4, 5);

export const session = (): Json => ({
  ...fixture('proof', 'ProofService.Session'),
  id: SESSION_ID,
  taskId: TASK_ID,
  closedAt: CLOSED_AT,
});
export const staleSession = (key: 'loaded' | 'changed'): Json => ({
  ...fixture('proof-stale', `ProofService.Session#${key}`),
  id: SESSION_ID,
  taskId: TASK_ID,
  closedAt: CLOSED_AT,
});
export function bigTable(rows = 160, cols = 12): Json {
  return {
    columns: Array.from({ length: cols }, (_, c) => ({
      name: c === 0 ? 'id' : `column_${c}`,
      type: c === 0 ? 'number' : 'text',
      definition: '',
    })),
    rows: Array.from({ length: rows }, (_, r) =>
      Array.from({ length: cols }, (_, c) => (c === 0 ? r + 1 : `value ${r + 1}.${c}`)),
    ),
  };
}

export const LONG_QUERY = Array.from(
  { length: 40 },
  (_, i) => `select ${i + 1} as line_${i + 1}${i < 39 ? ',' : ''}`,
).join('\n');

export function stepSnapshot(
  sessionId: string,
  rev: number,
  ordinal: number,
  base: 'table' | 'document' | 'keyvalue',
  patch: Json = {},
): ControlSnapshot {
  return {
    channel: IPC.proofStep,
    args: { sessionId, rev, ordinal },
    response: { ...fixture('proof', `ProofService.Step#${base}`), ordinal, ...patch },
  };
}

export const markdownSession = (): Json => ({
  ...fixture('proof-markdown', 'ProofService.Session'),
  id: SESSION_ID,
  taskId: TASK_ID,
  closedAt: CLOSED_AT,
});
export const markdownEditedSession = (): Json => ({
  ...fixture('proof-markdown', 'ProofService.Session#edited'),
  id: SESSION_ID,
  taskId: TASK_ID,
  closedAt: CLOSED_AT,
});
export const markdownViewStates = (): ProofViewStateEntry[] =>
  fixture('proof-markdown', 'ProofService.ViewState#scroll') as unknown as ProofViewStateEntry[];

export type MarkdownKey = 'table-bar' | 'pie' | 'flowchart' | 'sequence' | 'table-bar-new';

export function markdownStep(
  sessionId: string,
  rev: number,
  ordinal: number,
  key: MarkdownKey,
  patch: Json = {},
): ControlSnapshot {
  return {
    channel: IPC.proofStep,
    args: { sessionId, rev, ordinal },
    response: { ...fixture('proof-markdown', `ProofService.Step#${key}`), ordinal, ...patch },
  };
}

export const markdownText = (key: MarkdownKey): string =>
  String(fixture('proof-markdown', `ProofService.Step#${key}`).data.text);

export const MARKDOWN_KEYS: MarkdownKey[] = ['table-bar', 'pie', 'flowchart', 'sequence'];

export function markdownControl(
  extra: ControlSnapshot[] = [],
  patches: Record<number, Json> = {},
): ControlSnapshot[] {
  return [
    ...proofBoot(),
    { channel: IPC.proofSession, response: markdownSession() },
    ...MARKDOWN_KEYS.map((key, i) => markdownStep(SESSION_ID, 1, i + 1, key, patches[i + 1])),
    ...extra,
  ];
}

export function explainedControl(): ControlSnapshot[] {
  return [
    ...proofBoot(),
    {
      channel: IPC.proofSession,
      response: {
        ...fixture('proof-explained', 'ProofService.Session'),
        id: SESSION_ID,
        taskId: TASK_ID,
        closedAt: CLOSED_AT,
      },
    },
    {
      channel: IPC.proofStep,
      args: { sessionId: SESSION_ID, rev: 1, ordinal: 1 },
      response: { ...fixture('proof-explained', 'ProofService.Step#table'), ordinal: 1 },
    },
  ];
}

export function proofControl(extra: ControlSnapshot[] = []): ControlSnapshot[] {
  return [...proofBoot(), { channel: IPC.proofSession, response: session() }, ...extra];
}

export function viewState(
  ordinal: number,
  state: Partial<ProofViewStateEntry['state']> = {},
): ProofViewStateEntry {
  return {
    ordinal,
    state: {
      queryScrollTop: 0,
      resultScrollTop: 0,
      resultScrollLeft: 0,
      selection: null,
      selectedRow: null,
      expanded: [],
      columnWidths: {},
      ...state,
    },
  };
}

export async function openProofWindow(
  page: UiPage,
  baseUrl: string,
  key = 'proof-1',
): Promise<void> {
  await page.goto(`${baseUrl}?window=${key}`);
  await page.waitForSelector('[data-testid="proof-window"]');
}

export const RESULT_VIEWPORT = `[data-testid="proof-step-result"] ${part('grid-viewport')}`;

export async function diffClipboardImage(
  page: UiPage,
  shot: Buffer,
  index = 0,
): Promise<{ width: number; height: number; mean: number; over: number }> {
  return webPage(page).evaluate(
    async ({ b64, index }) => {
      const clip = (window as unknown as { __clipboardImages: Blob[] }).__clipboardImages[index];
      if (!clip) throw new Error('no copied image');
      const decode = async (blob: Blob): Promise<ImageData> => {
        const bmp = await createImageBitmap(blob);
        const c = document.createElement('canvas');
        c.width = bmp.width;
        c.height = bmp.height;
        const ctx = c.getContext('2d');
        if (!ctx) throw new Error('no 2d context');
        ctx.drawImage(bmp, 0, 0);
        return ctx.getImageData(0, 0, bmp.width, bmp.height);
      };
      const a = await decode(clip);
      const raw = atob(b64);
      const bytes = Uint8Array.from(raw, (ch) => ch.charCodeAt(0));
      const b = await decode(new Blob([bytes], { type: 'image/png' }));
      const width = Math.min(a.width, b.width);
      const height = Math.min(a.height, b.height);
      let sum = 0;
      let over = 0;
      for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
          const i = (y * a.width + x) * 4;
          const j = (y * b.width + x) * 4;
          let d = 0;
          for (let k = 0; k < 3; k++)
            d = Math.max(d, Math.abs((a.data[i + k] ?? 0) - (b.data[j + k] ?? 0)));
          sum += d;
          if (d > 48) over++;
        }
      }
      return { width, height, mean: sum / (width * height), over: over / (width * height) };
    },
    { b64: shot.toString('base64'), index },
  );
}

export type ImageKey = 'jpeg' | 'png' | 'svg' | 'tall';
export const IMAGE_KEYS: ImageKey[] = ['jpeg', 'png', 'svg', 'tall'];

export function imageStep(
  sessionId: string,
  rev: number,
  ordinal: number,
  key: ImageKey,
  patch: Json = {},
): ControlSnapshot {
  return {
    channel: IPC.proofStep,
    args: { sessionId, rev, ordinal },
    response: { ...fixture('proof-image', `ProofService.Step#${key}`), ordinal, ...patch },
  };
}

export function imageControl(
  extra: ControlSnapshot[] = [],
  target: Json = { sessionId: SESSION_ID },
): ControlSnapshot[] {
  return [
    ...proofBoot(target),
    {
      channel: IPC.proofSession,
      response: {
        ...fixture('proof-image', 'ProofService.Session'),
        id: SESSION_ID,
        taskId: TASK_ID,
        closedAt: CLOSED_AT,
      },
    },
    ...IMAGE_KEYS.map((key, i) => imageStep(SESSION_ID, 1, i + 1, key)),
    ...extra,
  ];
}

export const threeSteps = () => [
  stepSnapshot(SESSION_ID, 1, 1, 'table'),
  stepSnapshot(SESSION_ID, 1, 2, 'document'),
  stepSnapshot(SESSION_ID, 1, 3, 'keyvalue'),
];
