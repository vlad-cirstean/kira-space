import { expect, type Locator } from '@playwright/test';

// Monaco virtualises lines: `.view-lines` holds only the rendered subset of a large document.

/**
 * Full text of one `MonacoHost` mount (or the Locator wrapping it); '' while the attribute is
 * absent.
 */
export async function editorText(container: Locator): Promise<string> {
  const host = container.locator(
    'xpath=./descendant-or-self::*[contains(concat(" ", normalize-space(@class), " "), " monaco-host ")]',
  );
  await expect(host).toHaveAttribute('data-kira-editor-text', /^[\s\S]*$/);
  return (await host.getAttribute('data-kira-editor-text')) ?? '';
}

/**
 * The diff dialog's editor sides set `data-kira-diff-{original,modified}-text` on the diff host
 * once their models exist.
 */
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

/**
 * `boundingBox()`, retried: a decoration span can vanish and return as a new node, so polling
 * re-resolves the locator.
 */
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
