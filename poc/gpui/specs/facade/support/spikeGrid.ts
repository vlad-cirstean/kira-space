// The web setup opens a mocked connection and a tab; here the same rows are the grid's fixture.

import type { Page } from '@playwright/test';
import type { FacadePage } from '../page';
import { gridCell } from './grid';

export const CONTROL: unknown[] = [];
export const PORT: unknown[] = [];

const FIXTURE = `${__dirname}/../../../examples/grid/testdata/spike-grid.json`;

export async function connectAndOpenSpikeGrid(page: Page): Promise<void> {
  const facade = page as unknown as FacadePage;
  await facade.open('grid', ['--fixture', FIXTURE]);
  await gridCell(page, 0, 'id').boundingBox();
}
