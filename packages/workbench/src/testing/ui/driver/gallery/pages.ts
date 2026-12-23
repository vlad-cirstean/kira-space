import { join, resolve } from 'node:path';

export const HERE = __dirname;

/** The families `kira-gallery` draws, by its page names. */
export const PAGES = ['controls', 'forms', 'overlay', 'lists', 'panels', 'log-live'] as const;
export type GalleryPage = (typeof PAGES)[number];

/** Where `build.ts` puts a page, outside the sources the lint scripts read: the web run serves it,
 * the GPUI run opens `gallery-<page>`. */
export const distOf = (page: GalleryPage): string =>
  join(resolve(HERE, '../../../../../../..'), 'node_modules/.cache/kira-gallery', page);
