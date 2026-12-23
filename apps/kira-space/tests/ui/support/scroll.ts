import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { scroll } from '@workbench/testing/ui/driver/web';

export const scrollTop = (el: UiLocator) =>
  scroll(el)
    .read()
    .then((s) => s.top);

/** Sets `scrollTop`, waits until it sticks above 0 and returns the settled value. */
export async function scrollTo(el: UiLocator, top: number): Promise<number> {
  await scroll(el).to({ top });
  await expect.poll(() => scrollTop(el)).toBeGreaterThan(0);
  return scrollTop(el);
}
