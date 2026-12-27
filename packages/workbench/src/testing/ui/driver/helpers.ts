/** Helpers over the driver that more than one support file needs. */

import { clipboard, driverOf, style } from './ops.ts';
import type { UiLocator, UiPage } from './surface';

export { storedItem } from './ops.ts';

/** The app picks Cmd or Ctrl by the host's platform. */
export async function isMacUserAgent(_page: UiPage): Promise<boolean> {
  return process.platform === 'darwin';
}

/** `Date.now()` as the app sees it. */
export const appNow = (page: UiPage): Promise<number> => driverOf(page).now();

/** Empties the app's clipboard, so a later read shows only a later write. */
export const recordClipboard = (page: UiPage): Promise<void> => driverOf(page).clipboardReset();

export const lastClipboardWrite = (page: UiPage): Promise<string> => clipboard.read(page);

/** The write since `recordClipboard`: the clipboard keeps no history, so at most one value. */
export async function clipboardWrites(page: UiPage): Promise<string[]> {
  const text = await clipboard.read(page);
  return text ? [text] : [];
}

/** A window event the app listens for. The app has only its window's activation. */
export async function windowEvent(
  page: UiPage,
  type: 'blur' | 'focus' | 'visibilitychange',
): Promise<void> {
  // A window that shows itself again is one that was left and is come back to.
  if (type === 'visibilitychange') {
    await driverOf(page).windowActive(false);
    await driverOf(page).windowActive(true);
    return;
  }
  await driverOf(page).windowActive(type === 'focus');
}

/** A click that moves neither the scroll nor the focus. */
export const domClick = (locator: UiLocator): Promise<void> =>
  driverOf(locator.page()).pressHoldingFocus(locator);

/** Types `text` into the focused target, as a paste would put it there. */
export const pasteText = (target: UiLocator, text: string): Promise<void> =>
  target.page().keyboard.insertText(text);

/** Whether the topmost element at a viewport point is inside `[data-testid=testid]`. */
export const insideAt = (page: UiPage, x: number, y: number, testid: string): Promise<boolean> =>
  driverOf(page).insideAt(page.locator(`[data-testid="${testid}"]`), x, y);

/** Whether the line under a pane's divider is drawn: the pane keeps it as its bottom border. */
export async function dividerDrawn(_divider: UiLocator, pane: UiLocator): Promise<boolean> {
  return (await style(pane, 'border-bottom-width')) !== '0px';
}

/** A tree row's file icon: a named mark. */
export const fileIcon = (_page: UiPage, row: UiLocator, iconPart: string) => ({
  icon: row.locator(`${iconPart} [data-file-icon]`),
  drawnBy: 'data-file-icon',
});

// What the classes of a control express, read off a mark. Width is the label's.
const LOOK = [
  'color',
  'background-color',
  'border-color',
  'border-radius',
  'height',
  'opacity',
  'font-size',
  'font-weight',
];

/** The painted look of a control: equal values mean styled alike. */
export const classList = (_page: UiPage, target: UiLocator): Promise<string | null> =>
  Promise.all(LOOK.map(async (name) => `${name}:${await style(target, name)}`)).then((look) =>
    look.join(';'),
  );
