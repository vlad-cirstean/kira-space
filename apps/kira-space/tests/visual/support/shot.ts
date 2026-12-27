import { look, type UiLocator, type UiPage } from '../../ui/fixtures';

/** A region's look with the pointer parked in the corner, so nothing shows its hover. */
export async function shot(page: UiPage, target: UiLocator, name: string): Promise<void> {
  await page.mouse.move(2, 2);
  await look(target, `${name}.png`);
}
