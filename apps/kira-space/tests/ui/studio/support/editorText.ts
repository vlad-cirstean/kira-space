import { expect, type Locator } from '@playwright/test';

// Monaco virtualises lines: `.view-lines` holds only the rendered subset of a large document.

/** `container` is a Locator wrapping one `MonacoHost` mount or the mount's root itself (`descendant-or-self` covers both); returns its full text, or '' while the attribute is absent. */
export async function editorText(container: Locator): Promise<string> {
  const host = container.locator(
    'xpath=./descendant-or-self::*[contains(concat(" ", normalize-space(@class), " "), " monaco-host ")]',
  );
  // `toHaveAttribute` with a catch-all pattern auto-retries until the attribute is present (any value, including an empty document).
  await expect(host).toHaveAttribute('data-kira-editor-text', /^[\s\S]*$/);
  return (await host.getAttribute('data-kira-editor-text')) ?? '';
}

/** `ResponseDiffDialog.vue`'s diff editor sides are plain Monaco sub-editors, so the dialog sets `data-kira-diff-{original,modified}-text` on the diff host (`[data-testid="http-diff-merge"]`) once its models exist. */
export async function diffEditorText(
  container: Locator,
): Promise<{ original: string; modified: string }> {
  await expect(container).toHaveAttribute('data-kira-diff-original-text', /^[\s\S]*$/);
  const [original, modified] = await Promise.all([
    container.getAttribute('data-kira-diff-original-text'),
    container.getAttribute('data-kira-diff-modified-text'),
  ]);
  return { original: original ?? '', modified: modified ?? '' };
}

/** `locator.boundingBox()`, retried: a `{{variable}}` decoration span inside a live MonacoHost can vanish and return as a new DOM node (`scheduleLint`'s debounced `setModelMarkers` re-renders `.view-lines`), so `boundingBox()` can return null; polling re-resolves the locator each attempt. */
export async function stableBoundingBox(
  locator: Locator,
): Promise<{ x: number; y: number; width: number; height: number }> {
  let box: Awaited<ReturnType<Locator['boundingBox']>> = null;
  await expect
    .poll(async () => {
      box = await locator.boundingBox();
      return box !== null;
    })
    .toBe(true);
  if (!box) throw new Error('stableBoundingBox: locator never settled on a box');
  return box;
}

export const squash = (s: string): string => s.replace(/\s+/g, '');
