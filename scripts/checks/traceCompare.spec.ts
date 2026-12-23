import { expect, test } from 'bun:test';
import { blankLists } from './blankReport';
import { type CallTrace, compareTraces } from './traceCompare';

const trace = (...calls: [string, string][]): CallTrace => ({
  calls: calls.map(([channel, args]) => ({ channel, args })),
  misses: [],
});

test('a wrong, a missing and an extra call are each found', () => {
  const web = trace(['probe', '{"n":1}'], ['probe', '{"n":2}'], ['gone', '{}']);
  expect(compareTraces(web, web)).toEqual([]);
  expect(
    compareTraces(web, trace(['probe', '{"n":1}'], ['probe', '{"n":3}'], ['new', '{}'])),
  ).toEqual(['wrong probe: {"n":2} became {"n":3}', 'missing gone: {}', 'extra new: {}']);
});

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
