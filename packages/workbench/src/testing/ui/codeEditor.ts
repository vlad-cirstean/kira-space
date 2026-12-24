import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { MarkNode } from '@workbench/testing/ui/driver/host';
import { part } from '@workbench/testing/ui/driver/parts';
import { textsOf } from '@workbench/testing/ui/driver/selectors';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { webLocator } from '@workbench/testing/ui/webOnly';

// Shared steps for specs typing into a CodeTextEditor; Monaco virtualises lines, so full text is
// read from the debug attribute on the editor root.

/** The editor `container` is, or the ones under it. */
export function editorWithin(container: UiLocator): UiLocator {
  const editor = part('editor-host');
  return container.and(container.page().locator(editor)).or(container.locator(editor));
}

/** `host` is the config file's `data-testid` locator, which is the editor root itself. */
function editorRoot(host: UiLocator): UiLocator {
  return editorWithin(host).first();
}

export async function codeEditorText(host: UiLocator): Promise<string> {
  const root = editorRoot(host);
  await expect(root).toHaveAttribute('data-kira-editor-text', /^[\s\S]*$/);
  return (await root.getAttribute('data-kira-editor-text')) ?? '';
}

/** Replaces the whole text of the editor. */
export async function replaceCodeEditorText(
  page: UiPage,
  host: UiLocator,
  text: string,
): Promise<void> {
  await editorRoot(host).locator(part('editor-lines')).click();
  // The UI test pages report macOS, so Select All is Cmd+A.
  await page.keyboard.press('Meta+a');
  await page.keyboard.insertText(text);
  await expect.poll(() => codeEditorText(host)).toBe(text);
}

const manyColoured = (mark: MarkNode): boolean =>
  mark.testid === 'editor-line'
    ? new Set(textsOf(mark).flatMap((text) => (text.runs ?? []).map((run) => run.color))).size > 1
    : (mark.children ?? []).some((child) => !('text' in child) && manyColoured(child));

/** The editor root has the language, and one line paints at least two distinct token colours
 *  (a key and a value). Without a browser the colours are those the highlighter gives the line. */
export async function expectHighlighted(host: UiLocator, language: string): Promise<void> {
  const root = editorRoot(host);
  await expect(root).toHaveAttribute('data-language', language);
  const driver = otherDriver(root.page());
  if (driver) {
    await expect.poll(async () => manyColoured(await driver.markTree(root))).toBe(true);
    return;
  }
  await expect
    .poll(() =>
      webLocator(root.locator(part('editor-line'))).evaluateAll((lines) => {
        for (const line of lines) {
          const colours = new Set(
            [...line.querySelectorAll('span > span')].map((s) => getComputedStyle(s).color),
          );
          if (colours.size > 1) return true;
        }
        return false;
      }),
    )
    .toBe(true);
}
