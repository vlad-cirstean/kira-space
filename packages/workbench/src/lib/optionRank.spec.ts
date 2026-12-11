import { describe, expect, test } from 'bun:test';
import { rankOptions, sectionize } from './optionRank';
import type { PickerGroup, PickerOption } from './pickerOptions';

const opt = (label: string, extra: Partial<PickerOption> = {}): PickerOption => ({
  value: label,
  label,
  ...extra,
});
const values = (r: ReturnType<typeof rankOptions>) => r.ordered.map((x) => x.option.value);

describe('empty query', () => {
  const options = [opt('a'), opt('b'), opt('c'), opt('d', { disabled: true }), opt('e')];

  test('current leads, then recents, then caller order; nothing twice', () => {
    const r = rankOptions(options, [], '', { current: new Set(['c']), recent: ['e', 'c', 'a'] });
    expect(values(r)).toEqual(['c', 'e', 'a', 'b', 'd']);
    expect(r.ordered.map((x) => x.lead)).toEqual([true, true, true, false, false]);
  });

  test('recents skip unknown and disabled values and stop at 5', () => {
    const many = ['1', '2', '3', '4', '5', '6', '7'].map((v) => opt(v));
    const r = rankOptions([...options, ...many], [], '', {
      recent: ['gone', 'd', '7', '6', '5', '4', '3', '2'],
    });
    expect(values(r).slice(0, 5)).toEqual(['7', '6', '5', '4', '3']);
  });

  test('groups order the rest and a lead option leaves its group', () => {
    const groups: PickerGroup[] = [
      { id: 'x', label: 'X' },
      { id: 'y', label: 'Y' },
    ];
    const grouped = [opt('a', { group: 'y' }), opt('b', { group: 'x' }), opt('c', { group: 'y' })];
    const r = rankOptions(grouped, groups, '', { recent: ['c'] });
    expect(values(r)).toEqual(['c', 'b', 'a']);
    expect(sectionize(r.ordered, groups).map((s) => [s.label, s.options.length])).toEqual([
      ['', 1],
      ['X', 1],
      ['Y', 1],
    ]);
  });
});

describe('query', () => {
  const options = [
    opt('feat/current'),
    opt('feat/tracked'),
    opt('fix/invoice', { keywords: ['api'] }),
    opt('docs', { subtitle: 'tracked by Li' }),
    opt('track', { group: 'g' }),
  ];

  test('an exact label (any case) leads the fuzzy hits', () => {
    const r = rankOptions(options, [], 'TRACK');
    expect(values(r)[0]).toBe('track');
    expect(r.exact).toBe(false);
    expect(rankOptions(options, [], 'track').exact).toBe(true);
  });

  test('label hits precede keyword and subtitle hits, and groups dissolve', () => {
    const r = rankOptions(options, [{ id: 'g', label: 'G' }], 'track');
    expect(values(r)).toEqual(['track', 'feat/tracked', 'docs']);
    expect(r.grouped).toBe(false);
    expect(rankOptions(options, [], 'api').ordered[0]?.parts).toEqual([
      { text: 'fix/invoice', match: false },
    ]);
  });

  test('a typo and out-of-order terms still match', () => {
    expect(values(rankOptions(options, [], 'trck'))).toContain('feat/tracked');
    expect(values(rankOptions(options, [], 'tracked feat'))).toContain('feat/tracked');
  });

  test('a disabled option keeps its rank', () => {
    const r = rankOptions([opt('feat/a'), opt('feat/ab', { disabled: true })], [], 'feat/ab');
    expect(values(r)).toEqual(['feat/ab']);
    expect(r.ordered[0]?.option.disabled).toBe(true);
  });

  test('parts split the label at the matched runs', () => {
    const r = rankOptions([opt('feat/tracked')], [], 'trac');
    expect(r.ordered[0]?.parts).toEqual([
      { text: 'feat/', match: false },
      { text: 'trac', match: true },
      { text: 'ked', match: false },
    ]);
  });
});
