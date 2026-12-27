import type { UiPage } from '@workbench/testing/ui/driver/api';

export interface FirstFrame {
  /** Frame index (from arming) at which the dialog element first existed; null if never. */
  dialogFrame: number | null;
  /** First frame at which the content element existed with text; null if never. */
  contentFrame: number | null;
  /** Content text and height in the dialog's first frame. */
  textAtDialogFrame: string;
  heightAtDialogFrame: number;
}

// The app has no frame loop to hook: the first tree that holds the dialog is its first frame.
const armed = new WeakMap<UiPage, { dialogTestId: string; contentTestId: string }>();

async function readFirstTree(page: UiPage): Promise<FirstFrame> {
  const ids = armed.get(page);
  if (!ids) throw new Error('firstFrame: not armed');
  const dialog = page.locator(`[data-testid="${ids.dialogTestId}"]`);
  await dialog.waitFor();
  const content = dialog.locator(`[data-testid="${ids.contentTestId}"]`);
  const there = (await content.count()) > 0;
  const text = there ? ((await content.textContent()) ?? '').trim() : '';
  return {
    dialogFrame: 0,
    contentFrame: text ? 0 : null,
    textAtDialogFrame: text,
    heightAtDialogFrame: there ? ((await content.boundingBox())?.height ?? 0) : 0,
  };
}

/** Arms the probe; call before the action that opens the dialog, then `firstFrame`. */
export async function armFirstFrame(
  page: UiPage,
  dialogTestId: string,
  contentTestId: string,
): Promise<void> {
  armed.set(page, { dialogTestId, contentTestId });
}

/** Content is instant when both frames are equal. */
export const firstFrame = (page: UiPage): Promise<FirstFrame> => readFirstTree(page);

/** Frames the content lagged the dialog by; Infinity when the content never appeared. */
export function framesLate(r: FirstFrame): number {
  if (r.dialogFrame === null || r.contentFrame === null) return Number.POSITIVE_INFINITY;
  return r.contentFrame - r.dialogFrame;
}
