import { describe, expect, test } from 'bun:test';
import type { CargoMetadata, CargoPackage } from './cargo';
import { rustPackages, verdict } from './licenses';

const rust = (license: string, name = 'some-crate') =>
  verdict('rust', { name, version: '1.0.0', license });

describe('verdict', () => {
  test('an open licence passes, a gated or unknown one does not', () => {
    expect(rust('MIT OR Apache-2.0')).toBe('allow');
    expect(rust('Apache-2.0 OR GPL-2.0-only')).toBe('allow');
    expect(rust('(MIT OR Apache-2.0) AND Unicode-3.0')).toBe('allow');
    expect(rust('BUSL-1.1')).toBe('deny');
    expect(rust('MIT AND GPL-3.0-only')).toBe('review');
    expect(rust('')).toBe('unknown');
  });

  test('an accepted row covers only its crate and its licence', () => {
    expect(rust('MPL-2.0', 'cssparser')).toBe('allow');
    expect(rust('MPL-2.0')).toBe('review');
    expect(rust('GPL-3.0-only', 'cssparser')).toBe('review');
  });
});

describe('rustPackages', () => {
  const pkg = (id: string, license: string | null, deps: [string, string?][]): CargoPackage => ({
    id,
    name: id,
    version: '1.0.0',
    license,
    manifest_path: `/w/${id}/Cargo.toml`,
    features: {},
    metadata: null,
    dependencies: deps.map(([name, path]) => ({ name, path, kind: null, features: [] })),
  });
  const meta: CargoMetadata = {
    workspace_members: ['app', 'lib'],
    packages: [
      pkg('app', null, [['lib', '/w/lib'], ['serde']]),
      pkg('lib', null, []),
      pkg('serde', 'MIT/Apache-2.0', []),
      pkg('memchr', 'Unlicense OR MIT', []),
    ],
  };

  test('members are not third party; path dependencies are not direct ones', () => {
    const got = rustPackages(meta);
    expect(got.all.map((p) => p.name)).toEqual(['serde', 'memchr']);
    expect(got.all[0].license).toBe('MIT OR Apache-2.0');
    expect([...got.direct]).toEqual(['serde']);
  });
});
