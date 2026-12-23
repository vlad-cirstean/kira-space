import { onWeb } from '@workbench/testing/ui/driver/web';
import { expect, style, type UiLocator, type UiPage, webEval } from '../../fixtures';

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
