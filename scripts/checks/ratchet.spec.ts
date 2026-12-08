import { describe, expect, test } from 'bun:test';
import { lowerBaseline, raisedMetrics } from './ratchet';

describe('baseline comparison', () => {
  const baseline = { 'go.prod': 100, 'ts.prod': 50, 'family.cache': 4 };

  test('only a metric above its baseline is raised', () => {
    expect(raisedMetrics(baseline, { 'go.prod': 100, 'ts.prod': 51, 'family.cache': 3 })).toEqual([
      'ts.prod',
    ]);
    expect(raisedMetrics(baseline, { 'go.prod': 99, 'ts.prod': 50, 'family.cache': 4 })).toEqual(
      [],
    );
    expect(raisedMetrics(baseline, { 'family.new': 9 })).toEqual([]);
  });

  test('update lowers values, adopts new metrics and refuses a raise', () => {
    const r = lowerBaseline(baseline, {
      'go.prod': 90,
      'ts.prod': 55,
      'family.cache': 4,
      'family.new': 2,
    });
    expect(r.refused).toEqual(['ts.prod']);
    expect(r.next).toEqual({ 'family.cache': 4, 'family.new': 2, 'go.prod': 90, 'ts.prod': 50 });
    expect(r.changed).toBe(true);
    expect(lowerBaseline(baseline, baseline).changed).toBe(false);
  });

  test('strictNew counts an unbaselined key as 0 and drops a fixed one', () => {
    const strict = { strictNew: true };
    expect(raisedMetrics(baseline, { 'family.new': 1 }, strict)).toEqual(['family.new']);
    const r = lowerBaseline(baseline, { 'go.prod': 100, 'ts.prod': 49, 'family.new': 1 }, strict);
    expect(r.refused).toEqual(['family.new']);
    expect(r.next).toEqual({ 'go.prod': 100, 'ts.prod': 49 });
    expect(lowerBaseline(baseline, baseline, strict).changed).toBe(false);
  });
});
