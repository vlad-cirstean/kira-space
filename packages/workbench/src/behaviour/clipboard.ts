import { t } from '@theme/i18n';
import { useTimeoutFn } from '@vueuse/core';
import { ref } from 'vue';
import { errorText } from '../bridge/codedError';
import { announceApp } from './liveRegion';
import { TIMING } from './timing';

// Returns the underlying promise (most callers fire-and-forget) so a caller that surfaces action
// errors (documents/menu.ts's copy-document/copy-id) can await a real rejection (denied permission,
// unfocused window) instead of an unhandled rejection with nothing copied and no visible error:
// ContextMenu.vue's `onItemClick` is never awaited by its `@click`.
export function copyText(text: string): Promise<void> {
  return navigator.clipboard.writeText(text);
}

// copyOrReportError for callers with different error channels (a store field vs a callback) takes
// both as parameters.
//
// Not built on VueUse's useClipboard: its copy() swallows a clipboard.write() rejection and falls
// back to legacy document.execCommand silently, losing the "denied permission, unfocused window"
// failure this must surface. copyText's raw navigator.clipboard.writeText rejects on failure.
export async function copyOrReportError(
  text: string,
  onError: (message: string) => void,
  onSuccess?: () => void,
): Promise<void> {
  try {
    await copyText(text);
    onSuccess?.();
  } catch (err) {
    onError(errorText(err));
  }
}

/**
 * Copies text that is still being produced (an off-thread encode). The clipboard item holds the
 * pending promise, so the write starts inside the user gesture and WebKit does not reject it
 * once the text arrives late; falls back to awaiting first where ClipboardItem is missing.
 */
export async function copyOrReportErrorLazy(
  text: Promise<string>,
  onError: (message: string) => void,
  onSuccess?: () => void,
): Promise<void> {
  try {
    if (typeof ClipboardItem === 'undefined' || !navigator.clipboard.write) {
      await copyText(await text);
    } else {
      const blob = text.then((t) => new Blob([t], { type: 'text/plain' }));
      await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
    }
    onSuccess?.();
  } catch (err) {
    onError(errorText(err));
  }
}

/**
 * Copies a PNG that is still being rendered. The clipboard item holds the pending blob, so the
 * write starts inside the user gesture while the screenshot is taken.
 */
export async function copyImageOrReportErrorLazy(
  png: Promise<Blob>,
  onError: (message: string) => void,
  onSuccess?: () => void,
): Promise<void> {
  try {
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': png })]);
    onSuccess?.();
  } catch (err) {
    onError(errorText(err));
  }
}

/** Reads clipboard text; throws when the permission is denied or the window is unfocused. */
export function readClipboardText(): Promise<string> {
  return navigator.clipboard.readText();
}

async function copyWithAnnouncement(text: string, message?: string): Promise<string | null> {
  try {
    await copyText(text);
  } catch (err) {
    const detail = errorText(err);
    announceApp(t('common.copy.failed.error', { error: detail }));
    return detail;
  }
  announceApp(message ?? t('common.copy.copied.announce'));
  return null;
}

/** Copy and announce a whole message (`Copied name`) through the app live region, nothing else:
 *  for menu items, which close and have no control to flash. Resolves `false` after announcing a
 *  rejection. */
export async function copyAndAnnounce(text: string, message?: string): Promise<boolean> {
  return (await copyWithAnnouncement(text, message)) === null;
}

/**
 * Copy with feedback. `copy` resolves `true` on success; `copied` stays true for
 * `TIMING.copiedFeedback` (icon buttons swap to `check`, text buttons to "Copied"); a rejection
 * lands in `error`. Both outcomes are announced. Built on `copyText`, not VueUse `useClipboard`,
 * which swallows the `writeText` rejection `copyText` exists to surface.
 */
export function useCopy() {
  const copied = ref(false);
  const error = ref<string | null>(null);
  const { start } = useTimeoutFn(
    () => {
      copied.value = false;
    },
    TIMING.copiedFeedback,
    { immediate: false },
  );
  async function copy(text: string, opts: { message?: string } = {}): Promise<boolean> {
    error.value = await copyWithAnnouncement(text, opts.message);
    copied.value = error.value === null;
    if (copied.value) start();
    return copied.value;
  }
  return { copy, copied, error };
}
