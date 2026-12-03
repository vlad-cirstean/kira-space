import { t } from '@theme/i18n';
import { useTimeoutFn } from '@vueuse/core';
import { ref } from 'vue';
import { errorText } from '../bridge/codedError';
import { announceApp } from './liveRegion';
import { TIMING } from './timing';

// Returns the promise so callers can await a real rejection (denied permission, unfocused window)
// rather than an unhandled one.
export function copyText(text: string): Promise<void> {
  return navigator.clipboard.writeText(text);
}

// Not VueUse's useClipboard: its copy() swallows a rejection and falls back to legacy execCommand,
// losing the failure this must surface.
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

/** The item holds the pending promise so the write starts inside the user gesture (WebKit
 * rejects late ones); awaits first without ClipboardItem. */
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

/** The item holds the pending blob, so the write starts inside the user gesture. */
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

/** For menu items, which close and have no control to flash. Resolves `false` after announcing a
 * rejection. */
export async function copyAndAnnounce(text: string, message?: string): Promise<boolean> {
  return (await copyWithAnnouncement(text, message)) === null;
}

/** `copied` stays true for `TIMING.copiedFeedback`; both outcomes are announced. Not VueUse
 * `useClipboard`, which swallows the `writeText` rejection `copyText` exists to surface. */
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
