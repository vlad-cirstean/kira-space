// The {{variable}} hover tooltip must show the value and its explanation as distinct parts, and render a JSON-shaped value as
// something readable rather than one truncated line.
//
// No unit test covers `editor/hover.ts`'s hover glue: `MonacoHost.vue`'s hover provider maps straight into Monaco's
// `MarkdownString[]` contents, a thin mechanical transform inside a Vue component, which this app's convention does not
// unit-test (UI specs cover that layer; `tests/ui/api-ui-consistency.spec.ts`'s "shows its value" hover check exercises the
// value/caption split). `prettyJson` is the one piece of real logic here, and it earns its test.
import { describe, expect, test } from 'bun:test';
import { prettyJson } from '../../../frontend/src/studio/beautify';

describe('prettyJson — pretty-prints a JSON-shaped value, leaves anything else verbatim', () => {
  test('a JSON object re-indents', () => {
    expect(prettyJson('{"a":1,"b":"x"}')).toBe('{\n  "a": 1,\n  "b": "x"\n}');
  });

  test('a JSON array re-indents', () => {
    expect(prettyJson('[1,2,3]')).toBe('[\n  1,\n  2,\n  3\n]');
  });

  test('an integer above 2^53 keeps its digits', () => {
    expect(prettyJson('{"id":9007199254740993}')).toBe('{\n  "id": 9007199254740993\n}');
  });

  test('a bare string value (the common case — most variables are not JSON) is unchanged', () => {
    expect(prettyJson('https://api.example.com')).toBe('https://api.example.com');
  });

  test('invalid/non-JSON text is unchanged, not a throw', () => {
    expect(() => prettyJson('not { json at all')).not.toThrow();
    expect(prettyJson('not { json at all')).toBe('not { json at all');
  });
});
