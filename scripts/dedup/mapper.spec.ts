import { describe, expect, test } from 'bun:test';
import { mergePlan, type PlanUnit, type SpendLine, unfinished } from './mapper';

const unit = (u: string, kind: PlanUnit['kind'] = 'map'): PlanUnit => ({
  unit: u,
  kind,
  cards: [`${u}.go#f`],
  files: [`${u}.go`],
});
const spend = (u: string, discarded = false, kind: SpendLine['kind'] = 'map'): SpendLine => ({
  unit: u,
  kind,
  chapter: 'c',
  model: 'opus',
  agent: 'a',
  fresh: 1,
  total: 1,
  steps: 1,
  seconds: 1,
  cards: 1,
  ...(discarded ? { discarded } : {}),
});

describe('mergePlan', () => {
  test('keeps done map units and ref units, drops pending ones', () => {
    const old = [unit('R-S1', 'ref'), unit('M001'), unit('M002')];
    const got = mergePlan(old, [spend('M001')], [unit('M001'), unit('M002')]);
    expect(got.map((u) => u.unit)).toEqual(['R-S1', 'M001', 'M002', 'M003']);
    expect(got[1]).toBe(old[1]);
    expect(got[3].cards).toEqual(['M002.go#f']);
  });

  test('numbers after a done M003 and a discarded M004', () => {
    const old = [unit('M003'), unit('M004')];
    const got = mergePlan(old, [spend('M003'), spend('M004', true)], [unit('M001'), unit('M002')]);
    expect(got.map((u) => u.unit)).toEqual(['M003', 'M005', 'M006']);
  });

  test('--plan-flows numbers after a done F001 and a discarded F002, map units untouched', () => {
    const old = [unit('M001'), unit('F001', 'flow'), unit('F002', 'flow')];
    const sp = [spend('M001'), spend('F001', false, 'flow'), spend('F002', true, 'flow')];
    const got = mergePlan(
      old,
      sp,
      [unit('F001', 'flow'), unit('F002', 'flow')],
      () => false,
      'flow',
    );
    expect(got.map((u) => u.unit)).toEqual(['M001', 'F001', 'F003', 'F004']);
  });
});

describe('unfinished', () => {
  test('rendered map unit without a spend line is unfinished; discarded one is not', () => {
    const plan = [unit('M001'), unit('M002'), unit('M003')];
    const got = unfinished(plan, [spend('M002', true)], () => true);
    expect(got.map((u) => u.unit)).toEqual(['M001', 'M003']);
  });
});
