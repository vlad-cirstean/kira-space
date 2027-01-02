import { describe, expect, test } from 'bun:test';
import type { CargoDep, CargoPackage } from './cargo';
import { crateHits, dependents, panicHits, sidecarHits, unsafeHits } from './crates';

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

  test('the i18n crate depends on base crates only', () => {
    const wire = crate('kira-wire', 'wire');
    expect(messages(wire, crate('kira-i18n', 'i18n', [dep('kira-wire')]))).toHaveLength(1);
    const base = crate('kira-messages', 'base');
    const registry = dep('jiff', { path: undefined });
    const i18n = crate('kira-i18n', 'i18n', [dep('kira-messages'), registry]);
    expect(messages(base, i18n)).toEqual([]);
  });

  test('a base crate depends on base crates only, and any crate on a base crate', () => {
    const base = crate('kira-base', 'base');
    expect(messages(base, crate('kira-log', 'base', [dep('kira-base')]))).toEqual([]);
    expect(messages(base, crate('kira-service', 'service', [dep('kira-base')]))).toEqual([]);
    const wire = crate('kira-wire', 'wire');
    expect(messages(wire, crate('b', 'base', [dep('kira-wire')]))).toHaveLength(1);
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

describe('the Rust backend', () => {
  test('a service or assembly graph passes', () => {
    const tokio = dep('tokio', { path: undefined });
    expect(
      messages(
        crate('kira-wire', 'wire'),
        crate('kira-backend', 'backend', [dep('kira-wire')]),
        crate('kira-service', 'service', [dep('kira-backend'), tokio]),
        crate('kira-svc-git', 'service', [dep('kira-service')]),
        crate('kira-assembly', 'assembly', [dep('kira-svc-git')]),
        crate('kira-app', 'app', [dep('kira-assembly')]),
        crate('kira-headless', 'test', [dep('kira-assembly'), dep('kira-service')]),
      ),
    ).toEqual([]);
  });

  test('it reaches no gpui crate, by any name', () => {
    for (const name of ['gpui', 'gpui_platform', 'gpui-component']) {
      const gpui = dep(name, { path: undefined });
      expect(messages(crate('s', 'service', [gpui]))).toHaveLength(1);
      expect(messages(crate('kira-wire', 'wire', [gpui]))).toHaveLength(1);
    }
  });

  test('it reaches no crate of the app, however far', () => {
    for (const layer of ['query', 'i18n', 'ui', 'core', 'widget', 'slice', 'app']) {
      const reached = crate('v', layer);
      expect(messages(reached, crate('s', 'service', [dep('v')]))).toHaveLength(1);
      const middle = crate('m', 'wire', [dep('v')]);
      expect(messages(reached, middle, crate('a', 'assembly', [dep('m')]))).toHaveLength(1);
      expect(
        messages(reached, middle, crate('kira-backend', 'backend', [dep('m', { kind: 'dev' })])),
      ).toHaveLength(1);
    }
  });

  test('a dev-dependency of a reached crate is not compiled', () => {
    const middle = crate('m', 'wire', [dep('gpui', { kind: 'dev', path: undefined })]);
    expect(messages(middle, crate('s', 'service', [dep('m')]))).toEqual([]);
  });

  test('only app and test depend on assembly', () => {
    const assembly = crate('a', 'assembly');
    expect(messages(assembly, crate('s', 'service', [dep('a', { kind: 'dev' })]))).toHaveLength(1);
  });

  test('only assembly, service and test depend on service', () => {
    const service = crate('s', 'service');
    expect(messages(service, crate('v', 'app', [dep('s')]))).toHaveLength(1);
    expect(messages(service, crate('v', 'poc', [dep('s', { kind: 'dev' })]))).toHaveLength(1);
  });

  test('a runner crate depends on base and runner crates only', () => {
    const base = crate('kira-base', 'base');
    const proto = crate('p', 'runner', [dep('kira-base')]);
    expect(messages(base, proto, crate('j', 'runner', [dep('p')]))).toEqual([]);
    const wire = crate('kira-wire', 'wire');
    expect(messages(wire, crate('p', 'runner', [dep('kira-wire')]))).toHaveLength(1);
  });

  test('only runner, service and test depend on runner', () => {
    const runner = crate('p', 'runner');
    expect(messages(runner, crate('s', 'service', [dep('p')]))).toEqual([]);
    expect(messages(runner, crate('t', 'test', [dep('p')]))).toEqual([]);
    expect(messages(runner, crate('v', 'app', [dep('p')]))).toHaveLength(1);
  });

  test('a runner crate reaches no gpui crate and forbids unsafe', () => {
    const gpui = dep('gpui', { path: undefined });
    expect(messages(crate('p', 'runner', [gpui]))).toHaveLength(1);
    const bad = new Map([['c/src/lib.rs', 'fn a() {}']]);
    expect(unsafeHits(crate('p', 'runner'), bad)).toHaveLength(1);
  });

  test('every crate root forbids unsafe', () => {
    const service = crate('s', 'service');
    const good = '//! Base.\n\n#![forbid(unsafe_code)]\n';
    expect(unsafeHits(service, new Map([['c/src/lib.rs', good]]))).toEqual([]);
    const bad = new Map([
      ['c/src/lib.rs', '#![deny(unsafe_code)]'],
      ['c/src/bin/x.rs', 'fn main() {}'],
      ['c/src/a.rs', 'fn a() {}'],
    ]);
    expect(unsafeHits(service, bad)).toHaveLength(2);
    expect(unsafeHits(crate('t', 'test'), bad)).toEqual([]);
  });

  test('no profile aborts on panic', () => {
    expect(panicHits('[profile.release]\nstrip = "symbols"\n')).toEqual([]);
    expect(panicHits('[profile.release]\npanic = "abort"\n')).toHaveLength(1);
  });
});

describe('sidecarHits', () => {
  const file = (text: string) => new Map([['src/a.rs', text]]);

  test('only kira-backend names the sidecar', () => {
    const line = 'let path = dir.join("kira-backend");';
    expect(sidecarHits('kira-app', file(line))).toHaveLength(1);
    expect(sidecarHits('kira-app', file('use kira_backend::sidecar::Child;'))).toHaveLength(1);
    expect(sidecarHits('kira-app', file('const DATA: &str = "kira-data";'))).toHaveLength(1);
    expect(sidecarHits('kira-app', file('use kira_data::Reads;'))).toEqual([]);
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
