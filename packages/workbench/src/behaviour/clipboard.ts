import { errorText } from '../bridge/codedError';

// Returns the promise so callers can await a real rejection (denied permission, unfocused window)
// rather than an unhandled one.
function copyText(text: string): Promise<void> {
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
