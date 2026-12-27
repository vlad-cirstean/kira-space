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

  test('a view may drive the fake backend in its tests', () => {
    const fake = dep('kira-backend', { kind: 'dev', features: ['fake'] });
    expect(messages(crate('v', 'widget', [fake]))).toEqual([]);
  });

  test('test-support outside a test crate fails, by dependency or by feature', () => {
    const on = dep('gpui', { features: ['test-support'] });
    expect(messages(crate('v', 'slice', [on]))).toHaveLength(1);
    expect(messages(crate('v', 'app', [], { probe: ['gpui/test-support'] }))).toHaveLength(1);
  });

  test('a dev-dependency may turn on test-support', () => {
    const on = dep('gpui', { kind: 'dev', features: ['test-support'] });
    expect(messages(crate('v', 'slice', [on]))).toEqual([]);
  });

  test('a query crate that depends on a ui crate fails', () => {
    const ui = crate('kira-ui', 'ui');
    expect(messages(ui, crate('kira-query', 'query', [dep('kira-ui')]))).toHaveLength(1);
    expect(messages(ui, crate('kira-core', 'core', [dep('kira-ui')]))).toEqual([]);
  });

  test('the i18n crate depends on no workspace crate', () => {
    const wire = crate('kira-wire', 'wire');
    expect(messages(wire, crate('kira-i18n', 'i18n', [dep('kira-wire')]))).toHaveLength(1);
    const registry = dep('jiff', { path: undefined });
    expect(messages(crate('kira-i18n', 'i18n', [registry]))).toEqual([]);
  });

  test('a core crate that depends on a widget or a slice fails', () => {
    for (const layer of ['widget', 'slice']) {
      const core = crate('kira-core', 'core', [dep('v')]);
      expect(messages(crate('v', layer), core)).toHaveLength(1);
    }
    const query = crate('kira-query', 'query');
    expect(messages(query, crate('kira-core', 'core', [dep('kira-query')]))).toEqual([]);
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

  test('the app names it where it starts the backend, nowhere else', () => {
    const line = 'app.with_file_name("kira-backend")';
    const at = (path: string) => new Map([[path, line]]);
    expect(sidecarHits('kira-app', at('a/crates/kira-app/src/start.rs'))).toEqual([]);
    expect(sidecarHits('kira-app', at('a/crates/kira-app/src/main.rs'))).toHaveLength(1);
    expect(sidecarHits('kira-git', at('a/crates/kira-app/src/start.rs'))).toHaveLength(1);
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
