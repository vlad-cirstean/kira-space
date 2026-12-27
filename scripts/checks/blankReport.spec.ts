import { expect, test } from 'bun:test';
import { blankLists } from './blankReport';

test('a blank run separates a failure outside expect', () => {
  const failed = (title: string, message: string) => ({
    title,
    tests: [{ status: 'unexpected', results: [{ errors: [{ message }] }] }],
  });
  const lists = blankLists({
    suites: [
      {
        title: 'a.spec.ts',
        specs: [
          failed('claim', 'Error: \u001b[2mexpect(\u001b[22mlocator).toBeVisible() failed'),
          failed('throws', 'Error: boundingBox: no element'),
          { title: 'passes', tests: [{ status: 'expected', results: [] }] },
        ],
      },
    ],
  });
  expect(lists).toEqual({
    passed: ['a.spec.ts › passes'],
    claimed: ['a.spec.ts › claim'],
    elsewhere: ['a.spec.ts › throws'],
  });
});
