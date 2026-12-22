import { describe, expect, test } from 'bun:test';
import type { CargoDep, CargoPackage } from './cargo';
import { crateHits, dependents, sidecarHits } from './crates';

const dep = (name: string, more: Partial<CargoDep> = {}): CargoDep => ({
  name,
  kind: null,
  features: [],
  path: `/w/${name}`,
  ...more,
});

const crate = (
  name: string,
  layer: string | null,
  dependencies: CargoDep[] = [],
  features: Record<string, string[]> = {},
): CargoPackage => ({
  id: name,
  name,
  version: '0.0.0',
  license: null,
  manifest_path: `/w/${name}/Cargo.toml`,
  features,
  metadata: layer ? { kira: { layer } } : null,
  dependencies,
});

const messages = (...packages: CargoPackage[]) => crateHits(packages).map((h) => h.message);

describe('crateHits', () => {
  test('a layered graph passes', () => {
    expect(
      messages(
        crate('kira-wire', 'wire'),
        crate('kira-backend', 'backend', [dep('kira-wire')]),
        crate('kira-core', 'core', [dep('kira-wire')]),
        crate('kira-git', 'slice', [dep('kira-core')]),
        crate('kira-testhost', 'test', [dep('gpui', { features: ['test-support'] })]),
      ),
    ).toEqual([]);
  });

  test('a crate without a layer, or with an unknown one, fails', () => {
    expect(messages(crate('a', null))).toHaveLength(1);
    expect(messages(crate('a', 'view'))).toHaveLength(1);
  });

  test('slice to slice fails', () => {
    expect(
      messages(crate('kira-api', 'slice'), crate('kira-git', 'slice', [dep('kira-api')])),
    ).toHaveLength(1);
  });

  test('a view that depends on the backend fails', () => {
    for (const layer of ['ui', 'widget', 'slice']) {
      expect(messages(crate('v', layer, [dep('kira-backend')]))).toHaveLength(1);
    }
  });

  test('test-support outside a test crate fails, by dependency or by feature', () => {
    const on = dep('gpui', { kind: 'dev', features: ['test-support'] });
    expect(messages(crate('v', 'slice', [on]))).toHaveLength(1);
    expect(messages(crate('v', 'app', [], { probe: ['gpui/test-support'] }))).toHaveLength(1);
  });
});

describe('sidecarHits', () => {
  const file = (text: string) => new Map([['src/a.rs', text]]);

  test('only kira-backend names the sidecar', () => {
    const line = 'let path = dir.join("kira-backend");';
    expect(sidecarHits('kira-app', file(line))).toHaveLength(1);
    expect(sidecarHits('kira-app', file('use kira_backend::sidecar::Child;'))).toHaveLength(1);
    expect(sidecarHits('kira-backend', file(line))).toEqual([]);
    expect(sidecarHits('kira-app', file('use kira_backend::start;'))).toEqual([]);
    expect(sidecarHits('kira-app', file('// starts "kira-backend"'))).toEqual([]);
    expect(sidecarHits('grid', file('Source::Sidecar(s) => s.row_count(),'))).toEqual([]);
  });
});

describe('dependents', () => {
  const graph = [
    crate('wire', 'wire'),
    crate('backend', 'backend', [dep('wire')]),
    crate('app', 'app', [dep('backend')]),
    crate('other', 'poc'),
  ];

  test('follows dependents transitively', () => {
    expect(dependents(graph, ['wire'])).toEqual(['app', 'backend', 'wire']);
    expect(dependents(graph, ['app'])).toEqual(['app']);
  });

  test('an unknown name throws', () => {
    expect(() => dependents(graph, ['nope'])).toThrow('nope');
  });
});
