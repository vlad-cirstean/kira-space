import { createUiFixtures } from '@workbench/testing/ui/fixtures';

// One fixture per `gallery-<page>` view of `kira-testhost`.
type GalleryPage = 'controls' | 'forms' | 'overlay' | 'lists' | 'panels' | 'log-live';

const galleryTest = (page: GalleryPage, ready: string) =>
  createUiFixtures<object>({
    installMocks: async () => ({}),
    readySelector: `[data-testid="${ready}"]`,
    view: `gallery-${page}`,
  });

export const controlsTest = galleryTest('controls', 'button-ghost');
export const formsTest = galleryTest('forms', 'input-lg');
export const overlayTest = galleryTest('overlay', 'gallery-Dialog');
export const listsTest = galleryTest('lists', 'gallery-list');
export const panelsTest = galleryTest('panels', 'gallery-tabs');
export const logLiveTest = galleryTest('log-live', 'log-live');

export type * from '@workbench/testing/ui/driver/api';
export { expect } from '@workbench/testing/ui/driver/expect';
export { scroll, style } from '@workbench/testing/ui/driver/ops';
