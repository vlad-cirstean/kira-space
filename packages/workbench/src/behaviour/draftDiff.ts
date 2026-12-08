/** Arrays element-wise, plain objects by JSON, primitives `===`. Drafts are fresh copies, so
 * identity never means equal. */
export function valuesEqual(a: unknown, b: unknown): boolean {
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => v === b[i]);
  }
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    return JSON.stringify(a) === JSON.stringify(b);
  }
  return a === b;
}

/** Leaves of `current` that differ from `base`, walking `Object.keys(base)` so a new leaf needs no
 * edit; `undefined` when none. */
export function changedLeaves<S extends object>(base: S, current: S): Partial<S> | undefined {
  const changed: Partial<S> = {};
  let anyChanged = false;
  for (const key of Object.keys(base) as (keyof S)[]) {
    if (!valuesEqual(current[key], base[key])) {
      changed[key] = current[key];
      anyChanged = true;
    }
  }
  return anyChanged ? changed : undefined;
}
