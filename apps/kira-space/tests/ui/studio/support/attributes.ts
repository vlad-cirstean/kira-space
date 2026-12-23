import type { UiLocator } from '../../fixtures';

/** One attribute of every match. An element that leaves mid-read gives null; a poll reads again. */
export const attributeOfEach = async (locator: UiLocator, name: string) =>
  Promise.all(
    (await locator.all()).map((el) => el.getAttribute(name, { timeout: 500 }).catch(() => null)),
  );
