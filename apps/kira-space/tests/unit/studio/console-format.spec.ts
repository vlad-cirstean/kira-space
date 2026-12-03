import { describe, expect, test } from 'bun:test';
import { splitSqlScript } from '@shared/domain/sqlSplit';
import {
  formatConsoleText,
  joinFormattedStatements,
} from '../../../frontend/src/studio/views/console/format';
import { lexOptionsFor } from '../../../frontend/src/studio/views/shared/sqlIdent';

describe('formatConsoleText — mongodb', () => {
  test('one argument', async () => {
    expect(await formatConsoleText('mongodb', 'db.c.find({a:1})')).toEqual({
      text: 'db.c.find({\n  "a": 1\n})',
      ok: true,
      failures: [],
    });
  });

  test('an aggregate pipeline — the case the feature exists for', async () => {
    const result = await formatConsoleText(
      'mongodb',
      'db.widgets.aggregate([{$match:{a:1}},{$group:{_id:"$a"}}])',
    );
    expect(result).toEqual({
      text:
        'db.widgets.aggregate([\n' +
        '  {\n' +
        '    "$match": {\n' +
        '      "a": 1\n' +
        '    }\n' +
        '  },\n' +
        '  {\n' +
        '    "$group": {\n' +
        '      "_id": "$a"\n' +
        '    }\n' +
        '  }\n' +
        '])',
      ok: true,
      failures: [],
    });
  });

  test('two arguments — one per line at indent 2', async () => {
    expect(await formatConsoleText('mongodb', 'db.c.updateOne({a:1},{$set:{b:2}})')).toEqual({
      text:
        'db.c.updateOne(\n' +
        '  {\n' +
        '    "a": 1\n' +
        '  },\n' +
        '  {\n' +
        '    "$set": {\n' +
        '      "b": 2\n' +
        '    }\n' +
        '  }\n' +
        ')',
      ok: true,
      failures: [],
    });
  });

  test('no arguments — byte-identical, reported as an ordinary success with no failures', async () => {
    expect(await formatConsoleText('mongodb', 'db.c.countDocuments()')).toEqual({
      text: 'db.c.countDocuments()',
      ok: true,
      failures: [],
    });
  });

  test('a nested constructor argument is carried whole, never re-parsed', async () => {
    const result = await formatConsoleText(
      'mongodb',
      'db.c.find({_id: ObjectId("507f1f77bcf86cd799439011")})',
    );
    expect(result).toEqual({
      text: 'db.c.find({\n  "_id": ObjectId("507f1f77bcf86cd799439011")\n})',
      ok: true,
      failures: [],
    });
  });

  test('a trailing comma is dropped, not treated as an empty argument', async () => {
    expect(await formatConsoleText('mongodb', 'db.c.find({a:1,})')).toEqual({
      text: 'db.c.find({\n  "a": 1\n})',
      ok: true,
      failures: [],
    });
  });

  test('two ;-separated statements are rejoined with a blank line between them', async () => {
    const result = await formatConsoleText('mongodb', 'db.a.find({x:1});db.b.find({y:2})');
    expect(result).toEqual({
      text: 'db.a.find({\n  "x": 1\n});\n\ndb.b.find({\n  "y": 2\n})',
      ok: true,
      failures: [],
    });
  });

  test('an unsupported method fails with the linter own wording, text unchanged', async () => {
    const input = 'db.c.frobnicate({a:1})';
    expect(await formatConsoleText('mongodb', input)).toEqual({
      text: input,
      ok: false,
      reason: {
        key: 'studio.console.format.mongoMethod.error',
        params: { method: 'db.c.frobnicate()' },
      },
      failures: [
        {
          index: 0,
          reason: {
            key: 'studio.console.format.mongoMethod.error',
            params: { method: 'db.c.frobnicate()' },
          },
        },
      ],
    });
  });

  test('an unbalanced brace inside the argument fails, text unchanged', async () => {
    const input = 'db.c.find({a:1)';
    const result = await formatConsoleText('mongodb', input);
    expect(result.ok).toBe(false);
    expect(result.text).toBe(input);
    expect(result.failures).toEqual([
      { index: 0, reason: expect.objectContaining({ key: expect.any(String) }) },
    ]);
  });

  test('D13: one unparseable statement among three formats the other two, verbatim in place', async () => {
    const result = await formatConsoleText(
      'mongodb',
      'db.a.find({x:1});db.c.frobnicate({y:2});db.b.find({z:3})',
    );
    expect(result.ok).toBe(true);
    expect(result.failures).toEqual([
      {
        index: 1,
        reason: {
          key: 'studio.console.format.mongoMethod.error',
          params: { method: 'db.c.frobnicate()' },
        },
      },
    ]);
    expect(result.text).toBe(
      'db.a.find({\n  "x": 1\n});\n\ndb.c.frobnicate({y:2});\n\ndb.b.find({\n  "z": 3\n})',
    );
  });

  test('D13: every statement failing is still ok:false with the original text, statement count preserved', async () => {
    const input = 'db.c.frobnicate({x:1});db.d.frobnicate({y:2})';
    const result = await formatConsoleText('mongodb', input);
    expect(result.ok).toBe(false);
    expect(result.text).toBe(input);
    expect(result.failures).toHaveLength(2);
    expect(result.failures.map((f) => f.index)).toEqual([0, 1]);
  });
});

// Regression cases: none above end their input in ';', which is why the bug went unnoticed.
describe("formatConsoleText — D12 preserves the document's own trailing terminator", () => {
  test('a document ending in ";" still does', async () => {
    const result = await formatConsoleText('sqlite', 'select 1;');
    expect(result.ok).toBe(true);
    expect(result.text.endsWith(';')).toBe(true);
  });

  test('a document NOT ending in ";" still does not', async () => {
    const result = await formatConsoleText('sqlite', 'select 1');
    expect(result.ok).toBe(true);
    expect(result.text.endsWith(';')).toBe(false);
  });

  test('a multi-statement document keeps every internal ";" and its own trailing one', async () => {
    const result = await formatConsoleText('sqlite', 'select 1; select 2;');
    expect(result.ok).toBe(true);
    expect(result.text.match(/;/g)).toHaveLength(2);
    expect(result.text.endsWith(';')).toBe(true);
  });

  test('the mongo branch (which also goes through splitSqlStatements, F20) keeps a trailing ";" too', async () => {
    const result = await formatConsoleText('mongodb', 'db.c.find({a:1});');
    expect(result.ok).toBe(true);
    expect(result.text).toBe('db.c.find({\n  "a": 1\n});');
  });

  test('a document where every statement fails is returned byte-identical, terminator included', async () => {
    const input = 'db.c.frobnicate({x:1});';
    const result = await formatConsoleText('mongodb', input);
    expect(result.ok).toBe(false);
    expect(result.text).toBe(input);
  });
});

// `stmt.text` never carries its own ';': a plain join put it inside a trailing line comment, so the
// splitter saw one statement.
describe('joinFormattedStatements — F9', () => {
  test('no trailing comment: an ordinary join, unchanged', () => {
    expect(joinFormattedStatements(['SELECT 1', 'SELECT 2'], false)).toBe('SELECT 1;\n\nSELECT 2');
  });

  test('a "--" comment on the statement\'s own last line moves the ";" onto its own line', () => {
    expect(joinFormattedStatements(['SELECT 1 -- first', 'SELECT 2'], false)).toBe(
      'SELECT 1 -- first\n;\n\nSELECT 2',
    );
  });

  test('a "#" comment only triggers the same fix when hashComments is true (MySQL/ClickHouse)', () => {
    expect(joinFormattedStatements(['SELECT 1 # first', 'SELECT 2'], false)).toBe(
      'SELECT 1 # first;\n\nSELECT 2', // sqlite/postgres: plain join
    );
    expect(joinFormattedStatements(['SELECT 1 # first', 'SELECT 2'], true)).toBe(
      'SELECT 1 # first\n;\n\nSELECT 2',
    );
  });

  test('a comment on a non-last line needs no fix — only the last line reaches the separator', () => {
    expect(
      joinFormattedStatements(['SELECT\n  1 -- comment on line 1\nFROM t', 'SELECT 2'], false),
    ).toBe('SELECT\n  1 -- comment on line 1\nFROM t;\n\nSELECT 2');
  });

  test('the last statement never gets a trailing separator or the extra newline', () => {
    expect(joinFormattedStatements(['SELECT 1', 'SELECT 2 -- last'], false)).toBe(
      'SELECT 1;\n\nSELECT 2 -- last',
    );
  });
});

describe('formatConsoleText — F9 end to end, real sql-formatter output', () => {
  test('SQLite: a "--" comment right before the original ";" no longer merges the next statement in', async () => {
    const result = await formatConsoleText('sqlite', 'SELECT 1 -- first\n;\nSELECT 2;');
    expect(result.ok).toBe(true);
    expect(result.text).toContain('-- first\n;');
    expect(result.text).not.toMatch(/-- first;/);
  });

  test('MySQL: the same fix applies to a "#" comment, MySQL\'s own line-comment syntax', async () => {
    const result = await formatConsoleText('mysql', 'SELECT 1 # first\n;\nSELECT 2;');
    expect(result.ok).toBe(true);
    expect(result.text).toContain('# first\n;');
    expect(result.text).not.toMatch(/# first;/);
  });

  test('Mongo: a chained call after the closing paren is refused, not silently dropped', async () => {
    const input = 'db.c.find({}).limit(5)';
    const result = await formatConsoleText('mongodb', input);
    expect(result.ok).toBe(false);
    expect(result.text).toBe(input);
    expect(result.failures).toEqual([
      { index: 0, reason: { key: 'studio.console.format.trailing.error' } },
    ]);
  });
});

describe('formatConsoleText — mysql DELIMITER', () => {
  const script = [
    'select 1;',
    'DELIMITER $$',
    'CREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW BEGIN SET NEW.b = 1; END$$',
    'select 2 -- note',
    '$$',
    'DELIMITER ;',
    'select 3',
  ].join('\n');

  test('directive lines stay, each statement ends with its own delimiter', async () => {
    const result = await formatConsoleText('mysql', script);
    expect(result.ok).toBe(true);
    const lines = result.text.split('\n');
    expect(lines).toContain('DELIMITER $$');
    expect(lines).toContain('DELIMITER ;');
    expect(result.text).toMatch(/END\$\$/);
    expect(result.text).toMatch(/select\s+1;/);
  });

  test('a line comment before a custom delimiter moves it to the next line', async () => {
    const result = await formatConsoleText('mysql', script);
    expect(result.text).toContain('-- note\n$$');
  });

  test('an unterminated last statement stays unterminated', async () => {
    const result = await formatConsoleText('mysql', script);
    expect(result.text.trimEnd().endsWith(';')).toBe(false);
    expect(result.text.trimEnd().endsWith('3')).toBe(true);
  });

  test('formatting the output again keeps statements and delimiters', async () => {
    const once = await formatConsoleText('mysql', script);
    const twice = await formatConsoleText('mysql', once.text);
    const shape = (text: string) =>
      splitSqlScript(text, lexOptionsFor('mysql')).statements.map((s) => [s.text, s.delimiter]);
    expect(shape(once.text)).toHaveLength(4);
    expect(shape(twice.text)).toEqual(shape(once.text));
    expect(splitSqlScript(twice.text, lexOptionsFor('mysql')).directives).toHaveLength(2);
  });
});
