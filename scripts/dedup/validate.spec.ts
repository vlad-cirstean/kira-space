import { describe, expect, test } from 'bun:test';
import { loadVocabulary, parseLabel } from './schema';
import { type UnitContext, validateLines } from './validate';

const vocab = loadVocabulary();

const ctx: UnitContext = {
  slice: 'S001',
  files: ['a/x.go', 'a/y.go'],
  base: 'abc',
  skeleton: [
    { id: 'a/x.go#quote@10', file: 'a/x.go', line: 10, end: 20, kind: 'function', name: 'quote' },
    { id: 'a/x.go#Run@30', file: 'a/x.go', line: 30, end: 40, kind: 'method', name: 'Run' },
  ],
  lineCounts: new Map([
    ['a/x.go', 50],
    ['a/y.go', 5],
  ]),
  vocab,
  model: 'sonnet',
};

const edge = { err: '', order: '', cancel: '', other: '' };
const quote = {
  id: 'a/x.go#quote@10',
  kind: 'func',
  name: 'quote',
  file: 'a/x.go',
  line: 10,
  end: 20,
  lines: 11,
  generic: true,
  label: 'quote.sql-identifier.postgres',
  behavior: 'Double-quotes an identifier.',
  edge,
  proposed: null,
  vocab: 1,
};
const run = {
  ...quote,
  id: 'a/x.go#Run@30',
  kind: 'method',
  name: 'Run',
  line: 30,
  end: 40,
  generic: false,
  label: 'dispatch.message',
  edge: undefined,
};
const none = { kind: 'file-none', file: 'a/y.go', reason: 'types only' };
const done = { kind: 'slice-done', slice: 'S001', model: 'sonnet', records: 2, base: 'abc' };

const lines = (...rows: unknown[]) => rows.map((r) => JSON.stringify(r));
const problems = (rows: string[], c: UnitContext = ctx) => validateLines(rows, c).join('\n');

describe('validateLines', () => {
  test('accepts a complete slice file', () => {
    expect(validateLines(lines(quote, run, none, done), ctx)).toEqual([]);
  });

  test('rejects aliases, unknown terms and bad label shapes', () => {
    expect(problems(lines({ ...quote, label: 'check.sql-identifier' }, run, none, done))).toContain(
      'alias, use "validate"',
    );
    expect(problems(lines({ ...quote, label: 'quote.bogus' }, run, none, done))).toContain(
      'object "bogus" not in vocabulary',
    );
    expect(
      problems(lines({ ...quote, label: 'quote.sql-identifier.a-b-c-d' }, run, none, done)),
    ).toContain('not verb.object');
    expect(problems(lines({ ...quote, vocab: vocab.version + 1 }, run, none, done))).toContain(
      'vocab must be',
    );
  });

  test('checks skeleton coverage, copies and line arithmetic', () => {
    expect(problems(lines(quote, none, { ...done, records: 1 }))).toContain(
      'skeleton id a/x.go#Run@30 has no record',
    );
    expect(problems(lines(quote, quote, run, none, { ...done, records: 3 }))).toContain(
      'repeats line 1',
    );
    expect(problems(lines({ ...quote, end: 21, lines: 12 }, run, none, done))).toContain(
      '!= skeleton',
    );
    expect(problems(lines({ ...quote, lines: 5 }, run, none, done))).toContain(
      'lines 5 != end - line + 1',
    );
    expect(problems(lines({ ...quote, kind: 'method' }, run, none, done))).toContain(
      'for skeleton kind',
    );
  });

  test('requires edge on generic records and a range inside the file', () => {
    const { edge: _drop, ...bare } = quote;
    expect(problems(lines(bare, run, none, done))).toContain('edge must be an object');
    const shortFile = { ...ctx, lineCounts: new Map([['a/x.go', 15]]) };
    expect(problems(lines(quote, run, none, done), shortFile)).toContain('past the 15 lines');
  });

  test('added records need the id shape and a slice file', () => {
    const added = {
      ...quote,
      id: 'a/y.go#T@2',
      name: 'T',
      file: 'a/y.go',
      line: 2,
      end: 3,
      lines: 2,
      kind: 'type',
      added: true,
    };
    expect(validateLines(lines(quote, run, added, { ...done, records: 3 }), ctx)).toEqual([]);
    expect(
      problems(lines(quote, run, { ...added, id: 'wrong' }, { ...done, records: 3 })),
    ).toContain('added id must be');
  });

  test('every slice file needs a record or file-none, never both', () => {
    expect(problems(lines(quote, run, done))).toContain('file a/y.go has no record');
    const both = { ...none, file: 'a/x.go' };
    expect(problems(lines(quote, run, both, none, done))).toContain('which has records');
  });

  test('done marker: last, counted, right base and model', () => {
    expect(problems(lines(quote, done, run, none))).toContain(
      'slice-done must appear once, as the last',
    );
    expect(problems(lines(quote, run, none, { ...done, records: 9 }))).toContain(
      'records 9, found 2',
    );
    expect(problems(lines(quote, run, none, { ...done, base: 'zzz' }))).toContain('base zzz');
    expect(problems(lines(quote, run, none, { ...done, model: 'opus' }))).toContain(
      'decision says "sonnet"',
    );
    expect(problems(['{not json'])).toContain('not valid JSON');
  });
});

describe('parseLabel', () => {
  test('splits parts and honours the + marker only when allowed', () => {
    expect(parseLabel('quote.sql-identifier', false)).toEqual({
      verb: 'quote',
      object: 'sql-identifier',
      variant: null,
    });
    expect(parseLabel('+coalesce.event.window', true)?.verb).toBe('coalesce');
    expect(parseLabel('+coalesce.event.window', false)).toBeNull();
    expect(parseLabel('Quote.x', false)).toBeNull();
  });
});
