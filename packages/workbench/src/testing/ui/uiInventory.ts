import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Page } from '@playwright/test';

export interface UiInventoryRecord {
  role: string | null;
  slot: string | null;
  tag: string;
  /** Source file of the owning Vue component, else its name. */
  component: string | null;
  classes: string[];
  /** sha1 prefix of the computed-style signature. */
  sig: string;
  count: number;
  spec: string;
  launch: number;
}

interface RawRecord {
  key: string;
  style: string;
  role: string | null;
  slot: string | null;
  tag: string;
  component: string | null;
  classes: string[];
  count: number;
}

const CROP_MAX_WIDTH = 400;
const CROP_QUALITY = 0.6;

/** Records every matching element once per signature on a page, until `dumpUiInventory`. */
export async function installUiInventory(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const selector =
      '[role=dialog],[role=alertdialog],[role=menu],[role=menubar],[role=listbox],[role=tablist],' +
      '[role=grid],[role=table],[role=tree],[role=tooltip],[role=toolbar],[role=status],' +
      '[data-slot],button,input,select,textarea';
    const props = [
      'display',
      'font-size',
      'font-weight',
      'line-height',
      'padding',
      'gap',
      'border-radius',
      'border-width',
      'background-color',
      'color',
    ];
    const records = new Map<string, RawRecord>();
    const reps = new Map<string, WeakRef<Element>>();
    const componentOf = (el: Element): string | null => {
      const type = (el as unknown as { __vueParentComponent?: { type?: Record<string, string> } })
        .__vueParentComponent?.type;
      return type?.__file ?? type?.__name ?? null;
    };
    const record = (el: Element) => {
      const cs = getComputedStyle(el);
      const height = Math.round(el.getBoundingClientRect().height / 4) * 4;
      const style = `${props.map((p) => cs.getPropertyValue(p)).join('|')}|h${height}`;
      const role = el.getAttribute('role');
      const slot = el.getAttribute('data-slot');
      const tag = el.tagName.toLowerCase();
      const component = componentOf(el);
      const key = [tag, role, slot, component, style].join('\0');
      const hit = records.get(key);
      if (hit) {
        hit.count += 1;
        return;
      }
      const classes = [...el.classList].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
      records.set(key, { key, style, role, slot, tag, component, classes, count: 1 });
      reps.set(key, new WeakRef(el));
    };
    const visit = (node: Node) => {
      if (!(node instanceof Element)) return;
      if (node.matches(selector)) record(node);
      for (const el of node.querySelectorAll(selector)) record(el);
    };
    new MutationObserver((list) => {
      for (const m of list) for (const n of m.addedNodes) visit(n);
    }).observe(document, { childList: true, subtree: true });
    Object.assign(window, {
      __kiraUiInventory: {
        records: () => [...records.values()],
        rep: (key: string) => reps.get(key)?.deref() ?? null,
      },
    });
  });
}

interface InventoryHook {
  records: () => RawRecord[];
  rep: (key: string) => Element | null;
}

/** PNG to WebP at most `CROP_MAX_WIDTH` wide; browsers without WebP encoding emit PNG bytes. */
async function toWebp(page: Page, png: Buffer): Promise<Buffer> {
  const b64 = await page.evaluate(
    async ({ data, maxWidth, quality }) => {
      const bin = atob(data);
      const raw = Uint8Array.from(bin, (c) => c.charCodeAt(0));
      const blob = new Blob([raw], { type: 'image/png' });
      const bitmap = await createImageBitmap(blob);
      const scale = Math.min(1, maxWidth / bitmap.width);
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(bitmap.width * scale));
      canvas.height = Math.max(1, Math.round(bitmap.height * scale));
      canvas.getContext('2d')?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      const out = await new Promise<Blob | null>((res) =>
        canvas.toBlob(res, 'image/webp', quality),
      );
      if (!out) return data;
      const bytes = new Uint8Array(await out.arrayBuffer());
      let text = '';
      for (const b of bytes) text += String.fromCharCode(b);
      return btoa(text);
    },
    { data: png.toString('base64'), maxWidth: CROP_MAX_WIDTH, quality: CROP_QUALITY },
  );
  return Buffer.from(b64, 'base64');
}

async function crop(page: Page, key: string, file: string): Promise<void> {
  const handle = (
    await page.evaluateHandle(
      (k) => (window as unknown as { __kiraUiInventory: InventoryHook }).__kiraUiInventory.rep(k),
      key,
    )
  ).asElement();
  if (!handle || !(await handle.isVisible())) return;
  const png = await handle.screenshot({ type: 'png' }).catch(() => null);
  if (!png) return;
  // The inventory is best effort: an encode failure must not fail the spec.
  const webp = await toWebp(page, png).catch(() => null);
  if (!webp) return;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, webp);
}

/** Writes `<dir>/<slug>.<launch>.json` and one crop per signature not yet cropped. */
export async function dumpUiInventory(
  page: Page,
  dir: string,
  slug: string,
  launch: number,
  spec: string,
): Promise<void> {
  const raw = await page
    .evaluate(() =>
      (window as unknown as { __kiraUiInventory?: InventoryHook }).__kiraUiInventory?.records(),
    )
    .catch(() => undefined);
  if (!raw) return;
  const rows: UiInventoryRecord[] = raw.map((r) => ({
    role: r.role,
    slot: r.slot,
    tag: r.tag,
    component: r.component,
    classes: r.classes,
    sig: createHash('sha1').update(r.style).digest('hex').slice(0, 12),
    count: r.count,
    spec,
    launch,
  }));
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${slug}.${launch}.json`), JSON.stringify(rows));
  for (const [i, r] of raw.entries()) {
    const file = join(dir, 'crops', `${rows[i].sig}.webp`);
    if (!existsSync(file)) await crop(page, r.key, file);
  }
}
