import { afterEach } from 'bun:test';

// `control` and `data` are process-wide singletons: a stub left on a method leaks into later specs
// (CI file order decides). Call once per spec file; it restores a snapshot after every test.
export function restoreAfterEach<T extends object>(obj: T): void {
  const original = { ...obj };
  afterEach(() => {
    Object.assign(obj, original);
  });
}
