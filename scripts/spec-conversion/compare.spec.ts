import { describe, expect, test } from 'bun:test';
import { convert } from './codemod';
import { compareSources } from './compare';

const BEFORE = `import { expect, type Page } from '@playwright/test';
import { test } from './fixtures';

const ROWS = ['a', 'b'];

test.describe('grid', () => {
  test('selects', async ({ kira }) => {
    const page: Page = kira.window;
    for (const row of ROWS) await expect(page.locator('[data-row]')).toContainText(row);
    await expect(page.locator('[data-x]'), 'one row').toHaveText('abc', { timeout: 1000 });
    expect(await page.locator('[data-y]').count()).toBe(2);
    expect(await page.locator('[data-z]').evaluate((el) => el === document.activeElement)).toBe(true);
    await page.locator('[data-w]').waitFor({ state: 'visible' });
    await page.waitForTimeout(300);
    await expect.poll(() => page.locator('[data-v]').count()).toBeGreaterThan(3);
  });
});
`;

const failures = (after: string): string[] =>
  compareSources(BEFORE, after)
    .filter((d) => d.fail)
    .map((d) => d.message);

const converted = convert(BEFORE);

describe('compare', () => {
  test('the codemod output keeps every claim', () => {
    expect(converted).toContain('await expect(page.locator');
    expect(converted).toContain('toBeFocused()');
    expect(failures(converted)).toEqual([]);
  });

  test('driver names arrive through the one fixtures import', () => {
    expect(converted).not.toContain('testing/ui/driver');
    expect(converted).toMatch(/import \{[^}]*\bexpect\b[^}]*\} from '\.\/fixtures';/);
    expect(convert(converted)).toBe(converted);
  });

  // Each plants one weakening in the converted file.
  const PLANTED: Record<string, [string, string]> = {
    'a dropped assertion': ["expect(await page.locator('[data-y]').count()).toBe(2);", ''],
    'a looser matcher': ["toHaveText('abc'", "toContainText('abc'"],
    'another expected literal': ["toHaveText('abc'", "toHaveText('ab'"],
    'a regex for a string': ["toHaveText('abc'", 'toHaveText(/abc/'],
    'a lower bound lowered': ['toBeGreaterThan(3)', 'toBeGreaterThan(0)'],
    'a dropped message': [", 'one row')", ')'],
    'a dropped await': ["await expect(page.locator('[data-x]')", "expect(page.locator('[data-x]')"],
    'an added not': ['.toBe(2)', '.not.toBe(2)'],
    'a swallowed failure': ['.toBe(2);', '.toBe(2).catch(() => {});'],
    'a guarded claim': ['expect(await page.locator', 'if (ROWS) expect(await page.locator'],
    'a constant subject': ["await page.locator('[data-y]').count()", '2'],
    'fewer loop cases': ["['a', 'b']", "['a']"],
    'a raised timeout': ['timeout: 1000', 'timeout: 30_000'],
    'a dropped wait': ["await page.locator('[data-w]').waitFor({ state: 'visible' });", ''],
    'a skipped test': ["test('selects'", "test.skip('selects'"],
    'a skipped describe': ["test.describe('grid'", "test.describe.skip('grid'"],
    'an early return': ['for (const row', 'return;\n    for (const row'],
    'another test name': ["test('selects'", "test('select'"],
  };
  for (const [name, [from, to]] of Object.entries(PLANTED)) {
    test(`catches ${name}`, () => {
      expect(converted).toContain(from);
      expect(failures(converted.replace(from, to))).not.toEqual([]);
    });
  }

  test('a focus read may not become another matcher', () => {
    const after = converted.replace('toBeFocused()', 'toBeVisible()');
    expect(failures(after)).not.toEqual([]);
  });
});

const ACTING = `import { expect, test } from './fixtures';

test('acts', async ({ page }) => {
  const want = 'x';
  await page.locator('[data-a]').click();
  await checkGrid(page);
  const n = await page.locator('[data-n]').count();
  expect(n).toBe(3);
  expect(await page.locator('[data-t]').evaluate((el) => el.textContent)).toBe(want);
  await expect(page.locator('[data-gone]')).toHaveCount(0);
});
`;

describe('compare of what a test does', () => {
  const PLANTED: Record<string, [string, string]> = {
    'a lost click': ["await page.locator('[data-a]').click();", ''],
    'a forced click': ['.click()', '.click({ force: true })'],
    'a lost helper': ['await checkGrid(page);', ''],
    'a changed constant': ["const want = 'x'", "const want = ''"],
    'a read replaced by a value': ["await page.locator('[data-n]').count()", '3'],
    'a changed subject under a count of zero': ['[data-gone]', '[data-nowhere]'],
    'an equality become a substring': [
      "expect(await page.locator('[data-t]').evaluate((el) => el.textContent)).toBe(want)",
      "await expect(page.locator('[data-t]')).toContainText(want)",
    ],
  };
  for (const [name, [from, to]] of Object.entries(PLANTED)) {
    test(`catches ${name}`, () => {
      const after = ACTING.replace(from, to);
      expect(after).not.toBe(ACTING);
      expect(compareSources(ACTING, after).filter((d) => d.fail)).not.toEqual([]);
    });
  }

  test('an unchanged file passes', () => {
    expect(compareSources(ACTING, ACTING)).toEqual([]);
  });
});
