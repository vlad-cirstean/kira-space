import { describe, expect, test } from 'bun:test';
import { queryWords, splitWords } from './words';

describe('splitWords', () => {
  test('camel, acronym runs and digits', () => {
    expect(splitWords('readOpsFromHTTPServer')).toEqual(['read', 'ops', 'from', 'http', 'server']);
    expect(splitWords('parseSHA1Sum')).toEqual(['parse', 'sha', '1', 'sum']);
    expect(splitWords('XMLHttpRequest')).toEqual(['xml', 'http', 'request']);
  });
  test('snake, kebab and dotted labels', () => {
    expect(splitWords('read_row-second.client')).toEqual(['read', 'row', 'second', 'client']);
    expect(splitWords('read.row.mysql-second-client')).toEqual([
      'read',
      'row',
      'mysql',
      'second',
      'client',
    ]);
  });
});

describe('queryWords', () => {
  test('drops stopwords, single characters and repeats', () => {
    expect(queryWords('I need to read the Row row of a table')).toEqual(['read', 'row', 'table']);
  });
});
