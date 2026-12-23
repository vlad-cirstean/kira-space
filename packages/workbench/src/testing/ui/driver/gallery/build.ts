#!/usr/bin/env bun
/**
 * Builds the web twin of the GPUI gallery: one page per family, `dist/<page>/`, never part of the
 * app's bundle. The app's own vite config supplies aliases and plugins; this file only picks the
 * page and the output.
 *
 *   bun packages/workbench/src/testing/ui/driver/gallery/build.ts [page...]
 */
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { build } from 'vite';
import { distOf, HERE, PAGES } from './pages';

const APP_CONFIG = resolve(HERE, '../../../../../../../apps/kira-space/frontend/vite.config.ts');

const wanted = process.argv.slice(2);
if (import.meta.main) {
  for (const page of PAGES) {
    const pascal = page.replace(/(^|-)(\w)/g, (_, __, c: string) => c.toUpperCase());
    const source = join(HERE, 'pages', `${pascal}Page.vue`);
    if ((wanted.length > 0 && !wanted.includes(page)) || !existsSync(source)) continue;
    await build({
      configFile: APP_CONFIG,
      root: HERE,
      logLevel: 'warn',
      define: { __GALLERY_PAGE__: JSON.stringify(pascal) },
      build: { outDir: distOf(page), emptyOutDir: true },
    });
    console.log(`gallery: built ${page}`);
  }
}
