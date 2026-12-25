import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  type BeautifyResult,
  beautifyJson,
  beautifyXml,
  scanJson,
  scanXml,
} from '../../../frontend/src/studio/beautify';
import { beautifyShellText } from '../../../frontend/src/studio/views/shared/document/ejson';

// Golden output from the pre-library implementation; guards a jsonc-parser or htmlparser2 upgrade
// against byte drift.

interface Corpus {
  json: string[];
  jsonInvalid: string[];
  xml: string[];
  xmlInvalid: string[];
  shell: string[];
}
interface JsonGolden {
  indented: BeautifyResult;
  compact: BeautifyResult;
  scan: { ok: boolean; offset?: number };
}
interface XmlGolden {
  indented: BeautifyResult;
  compact: BeautifyResult;
  scanOk: boolean;
}

const dir = join(
  import.meta.dir,
  '../../../../kira-space-gpui/crates/kira-studio/testdata/beautify',
);
const corpus: Corpus = JSON.parse(readFileSync(join(dir, 'corpus.json'), 'utf8'));
const golden: {
  json: Record<string, JsonGolden>;
  xml: Record<string, XmlGolden>;
  shell: Record<string, Omit<XmlGolden, 'scanOk'>>;
} = JSON.parse(readFileSync(join(dir, 'golden.json'), 'utf8'));

test('json corpus matches golden output', () => {
  for (const t of [...corpus.json, ...corpus.jsonInvalid]) {
    const g = golden.json[t];
    expect({
      indented: beautifyJson(t, 'indented'),
      compact: beautifyJson(t, 'compact'),
      scan: scanJson(t),
    }).toEqual(g);
  }
});

test('xml corpus matches golden output', () => {
  for (const t of [...corpus.xml, ...corpus.xmlInvalid]) {
    const g = golden.xml[t];
    expect({
      indented: beautifyXml(t, 'indented'),
      compact: beautifyXml(t, 'compact'),
      scanOk: scanXml(t).ok,
    }).toEqual(g);
  }
});

test('shell corpus matches golden output', () => {
  for (const t of corpus.shell) {
    expect({
      indented: beautifyShellText(t, 'indented'),
      compact: beautifyShellText(t, 'compact'),
    }).toEqual(golden.shell[t]);
  }
});

function lcg(start: number): (n: number) => number {
  let seed = start;
  return (n) => {
    seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff;
    return Math.floor((seed / 0x80000000) * n);
  };
}

function mutate(seed: string, alphabet: string, rnd: (n: number) => number): string {
  let t = seed;
  const ops = 1 + rnd(3);
  for (let k = 0; k < ops; k++) {
    const at = rnd(t.length + 1);
    const op = rnd(3);
    const c = alphabet[rnd(alphabet.length)];
    if (op === 0) t = t.slice(0, at) + c + t.slice(at);
    else if (op === 1) t = t.slice(0, at) + t.slice(at + 1);
    else t = t.slice(0, at) + c + t.slice(at + 1);
  }
  return t;
}

const jsonAccepts = (t: string): boolean => {
  try {
    JSON.parse(t);
    return true;
  } catch {
    return false;
  }
};

test('json fuzz: strict acceptance and whitespace-only changes', () => {
  const seeds = [
    '{"a":[1,2.5e-3,-0,"x\\n"],"b":{"c":null,"d":true}}',
    '[{"k":"v"},[],{},12345678901234567890]',
  ];
  const alphabet = '{}[],:"\\ \n1-e.tnux0/*\t';
  const rnd = lcg(42);
  for (let n = 0; n < 2000; n++) {
    const t = mutate(seeds[rnd(seeds.length)], alphabet, rnd);
    const ok = scanJson(t).ok;
    expect(ok).toBe(jsonAccepts(t));
    if (!ok) continue;
    const ind = beautifyJson(t, 'indented');
    const cmp = beautifyJson(t, 'compact');
    expect(ind.ok && cmp.ok).toBe(true);
    expect(beautifyJson(cmp.text, 'indented').text).toBe(ind.text);
    expect(beautifyJson(ind.text, 'compact').text).toBe(cmp.text);
  }
});

test('xml fuzz: never throws, output is a fixed point', () => {
  const alphabet = `<>/!?-[]"'=ab \n&;`;
  // Text trim() also strips U+FEFF/NBSP: a lone BOM text node yields an empty line, so the output
  // is not a fixed point.
  const seeds = corpus.xml.filter((s) => !s.includes('\uFEFF'));
  const rnd = lcg(7);
  for (let n = 0; n < 2000; n++) {
    const t = mutate(seeds[rnd(seeds.length)], alphabet, rnd);
    const ind = beautifyXml(t, 'indented');
    const cmp = beautifyXml(t, 'compact');
    expect(scanXml(t).ok).toBe(ind.ok);
    if (ind.ok) {
      expect(beautifyXml(ind.text, 'indented').text).toBe(ind.text);
      expect(beautifyXml(beautifyXml(ind.text, 'compact').text, 'indented').text).toBe(ind.text);
    }
    if (cmp.ok) expect(beautifyXml(cmp.text, 'compact').text).toBe(cmp.text);
  }
});
