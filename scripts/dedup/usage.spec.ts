import { expect, test } from 'bun:test';
import { auditProblems, forbiddenIn, sumUsage, toolCalls } from './usage';

const explore = {
  message: {
    id: 'm1',
    content: [
      {
        type: 'tool_use',
        name: 'mcp__codegraph__codegraph_explore',
        input: { projectPath: '/home/user/kira-space/.claude/worktrees/base' },
      },
    ],
  },
};
const lines = (...l: object[]): string => l.map((x) => JSON.stringify(x)).join('\n');
const injected = { message: { role: 'user', content: 'i18n catalogs, whole catalog' } };
const result = (t: string): object => ({
  message: { role: 'user', content: [{ type: 'tool_result', content: t }] },
});

test('injected context is ignored', () => {
  const p = auditProblems(lines(injected, explore), 'f');
  expect(p.filter((x) => x.startsWith('forbidden'))).toEqual([]);
});

test('tool result hit is caught', () => {
  const p = auditProblems(lines(injected, explore, result('read testdata/ledger.json')), 'f');
  expect(p.some((x) => x.startsWith('forbidden'))).toBe(true);
});

test('source comment naming a catalog passes, catalog artifact fails', () => {
  const ok = auditProblems(lines(explore, result('re-check against the catalog')), 'f');
  expect(ok.filter((x) => x.startsWith('forbidden'))).toEqual([]);
  const bad = auditProblems(lines(explore, result('cat scripts/dedup/catalog.ts')), 'f');
  expect(bad.some((x) => x.startsWith('forbidden'))).toBe(true);
});

test('tool calls merge across lines of one message id', () => {
  const text = lines(explore, { message: { id: 'm1', content: [{ type: 'text', text: 'done' }] } });
  expect(toolCalls(text, /./, /codegraph_explore/).length).toBe(1);
  expect(auditProblems(text, 'b')).toEqual([]);
});

test('a repeated tool_use block counts once, distinct blocks both count', () => {
  const use = (id: string): object => ({
    message: { id: 'm2', content: [{ type: 'tool_use', id, name: 'Bash', input: { id } }] },
  });
  expect(toolCalls(lines(use('t1'), use('t1')), /./).length).toBe(1);
  expect(toolCalls(lines(use('t1'), use('t2')), /./).length).toBe(2);
  expect(sumUsage(lines(use('t1'), use('t2'))).steps).toBe(2);
});

test('--audit pattern only in the prompt passes, in a tool input fails', () => {
  const prompt = { message: { role: 'user', content: 'never read testdata/confirmed.json' } };
  expect(forbiddenIn(lines(prompt, explore), ['confirmed\\.json'])).toEqual([]);
  const read = {
    message: {
      id: 'm2',
      content: [
        { type: 'tool_use', name: 'Read', input: { file_path: 'testdata/confirmed.json' } },
      ],
    },
  };
  expect(forbiddenIn(lines(prompt, read), ['confirmed\\.json'])).toHaveLength(1);
});
