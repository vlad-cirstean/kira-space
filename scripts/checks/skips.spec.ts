import { describe, expect, test } from 'bun:test';
import { classifyLine } from './skips';

const kinds = (path: string, line: string, next?: string) =>
  classifyLine(path, line, next).map((h) => h.kind);

describe('classifyLine', () => {
  const rows: [string, string, string[], string?][] = [
    ['a.spec.ts', "test.only('x', () => {", ['hard']],
    ['a.spec.ts', "test.describe.only('x', () => {", ['hard']],
    ['a.spec.ts', "studioTest.fixme('x', () => {", ['hard']],
    ['a.spec.ts', "xit('x', () => {", ['hard']],
    ['a.spec.ts', "fit('x', () => {", ['hard']],
    ['a.spec.ts', 'attached.fit.fit();', []],
    ['a.spec.ts', 'addon.fit();', []],
    ['a.spec.ts', "test.skip('declared', async () => {", ['hard']],
    ['a.spec.ts', "describe.skip('suite', () => {", ['hard']],
    ['a.spec.ts', "test.skip(!worldEnabled('idle'));", ['skip.ts']],
    ['a.spec.ts', "test.skip(process.env.CI === 'y', 'no ci');", ['skip.ts']],
    ['a.spec.ts', 'test.skip(true, MSG);', ['skip.ts']],
    ['a.spec.ts', 'test.skip(', ['skip.ts'], '  !dockerUp,'],
    ['a.spec.ts', 'test.skip(', ['hard'], "  'wrapped title', () => {"],
    ['a.spec.ts', "test.skipIf(!ok)('x', () => {", ['skip.ts']],
    ['a.spec.ts', "// test.only('x') in a comment", []],
    ['a.spec.ts', 'const s = "test.only(\'x\')";', []],
    ['a.spec.ts', '// TODO: later', ['todo']],
    ['a.spec.ts', 'const XXXX = 1; // FIXMEs', []],
    ['site/scripts/docsRules.ts', 'matchAll(/TODO|FIXME/g)', []],
    ['a_test.go', '\tt.Skip("no git")', ['skip.go']],
    ['a_test.go', '\tt.Skipf("no %s", x)', ['skip.go']],
    ['a_test.go', '\t// t.Skip("old")', []],
    ['a.sh', 'echo "HACK around"', ['todo']],
    ['a.sh', 'test.only(', []],
    ['a.rs', '#[ignore]', ['hard']],
    ['a.rs', '    #[ignore = "slow"]', ['hard']],
    ['a.rs', '#[cfg_attr(miri, ignore)]', ['hard']],
    ['a.rs', '    todo!()', ['hard']],
    ['a.rs', 'fn f<\'a>(x: &\'a str) { unimplemented!("no") }', ['hard']],
    ['a.rs', "if c == '\"' { todo!() }", ['hard']],
    ['a.rs', '#[allow(dead_code)]', ['allow.rs']],
    ['a.rs', '#![allow(', ['allow.rs']],
    ['a.rs', '#[expect(dead_code)]', ['allow.rs']],
    ['a.rs', '// #[ignore] and todo!()', []],
    ['a.rs', 'let s = "#[ignore] todo!()";', []],
    ['a.rs', '#[cfg(test)]', []],
  ];
  for (const [path, line, want, next] of rows) {
    test(`${path}: ${line}`, () => {
      expect(kinds(path, line, next)).toEqual(want);
    });
  }
});
