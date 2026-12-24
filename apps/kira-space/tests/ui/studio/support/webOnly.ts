import { clipboard, onWeb } from '@workbench/testing/ui/driver/web';
import { pasteText } from '@workbench/testing/ui/webOnly';
import { expect, part, style, type UiLocator, type UiPage, webEval } from '../../fixtures';

/** The inline colour of a cell; GPUI marks have none, and the computed colour covers them. */
export async function inlineColorOf(page: UiPage, cell: UiLocator): Promise<string> {
  let inline = '';
  await onWeb(page, async () => {
    inline = await webEval(cell, (el) => (el as HTMLElement).style.color);
  });
  return inline;
}

/**
 * `.search-match-current` needs `color: var(--kira-bg)`, or inherited light-grey text sits at about
 * 1.45:1 on the navigated cell. GPUI's colour tokens cover it natively.
 */
export async function expectCurrentMatchContrast(page: UiPage): Promise<void> {
  await onWeb(page, async () => {
    const [match, background] = await webEval(page, () => {
      const el = document.querySelector('.search-match-current');
      const probe = document.createElement('div');
      probe.style.color = 'var(--kira-bg)';
      document.body.appendChild(probe);
      const resolved: [string | null, string] = [
        el ? getComputedStyle(el).color : null,
        getComputedStyle(probe).color,
      ];
      probe.remove();
      return resolved;
    });
    expect(match).toBe(background);
  });
}

/** A selected row carries an inset shadow; a GPUI mark has no shadow to read. */
export async function expectShadowOnWeb(page: UiPage, row: UiLocator): Promise<void> {
  await onWeb(page, async () => {
    expect(await style(row, 'box-shadow')).not.toBe('none');
  });
}

/** A chosen toggle: the web states `data-state`, a GPUI mark `data-pressed`. */
export async function expectToggledOn(page: UiPage, toggle: UiLocator): Promise<void> {
  let web = false;
  await onWeb(page, async () => {
    web = true;
    await expect(toggle).toHaveAttribute('data-state', 'on');
  });
  if (!web) await expect(toggle).toHaveAttribute('data-pressed', 'true');
}

/** Monaco draws the changed line; the native diff states its two texts, which every run reads. */
export async function expectModifiedLineOnWeb(
  page: UiPage,
  diff: UiLocator,
  hasText: string,
): Promise<void> {
  await onWeb(page, async () => {
    const line = diff.locator(`${part('diff-modified')} ${part('editor-line')}`);
    await expect(line.filter({ hasText })).toBeVisible();
  });
}

/** The selected cells of a console result: the web states a class, a GPUI mark `data-selected`. */
export async function selectedResultCells(page: UiPage, scope: UiLocator): Promise<UiLocator> {
  let web = false;
  await onWeb(page, async () => {
    web = true;
  });
  const cell = '[data-testid="console-result-cell"]';
  return scope.locator(web ? `${cell}.kira-cell-selected` : `${cell}[data-selected="true"]`);
}

export async function expectResultCellSelected(
  page: UiPage,
  cell: UiLocator,
  selected = true,
): Promise<void> {
  await expectState(page, cell, /kira-cell-selected/, 'data-selected', selected);
}

export async function expectCellMasked(
  page: UiPage,
  cell: UiLocator,
  masked = true,
): Promise<void> {
  await expectState(page, cell, /cell-masked/, 'data-masked', masked);
}

/** Monaco classes the highlighted suggestion `focused`, a GPUI mark states it selected. */
export async function expectSuggestionFocused(
  page: UiPage,
  option: UiLocator,
  focused = true,
): Promise<void> {
  await expectState(page, option, /focused/, 'data-selected', focused);
}

async function expectState(
  page: UiPage,
  target: UiLocator,
  webClass: RegExp,
  attribute: string,
  on: boolean,
): Promise<void> {
  let web = false;
  await onWeb(page, async () => {
    web = true;
    const classed = expect(target);
    await (on ? classed : classed.not).toHaveClass(webClass);
  });
  if (!web) await expect(target).toHaveAttribute(attribute, String(on));
}

/** A paste as one clipboard event: the web dispatches it, GPUI takes it from the clipboard. */
export async function pasteIntoEditor(
  page: UiPage,
  target: UiLocator,
  text: string,
): Promise<void> {
  let web = false;
  await onWeb(page, async () => {
    web = true;
    await pasteText(target, text);
  });
  if (web) return;
  await clipboard.write(page, text);
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+v' : 'Control+v');
}

/** The editor's read-only input: the web's `readonly` textarea, a GPUI mark's `data-readonly`. */
export async function expectReadOnlyInput(page: UiPage, input: UiLocator): Promise<void> {
  let web = false;
  await onWeb(page, async () => {
    web = true;
    await expect(input).toHaveAttribute('readonly', 'true');
  });
  if (!web) await expect(input).toHaveAttribute('data-readonly', 'true');
}
