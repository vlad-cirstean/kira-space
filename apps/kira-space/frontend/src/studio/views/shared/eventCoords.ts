// A template handler closing over a v-for variable cannot be cached by Vue's compiler, so each row/cell allocates a
// closure per render. Bind a module-scope `on*FromEvent` function and recover row/column from a data-* attribute;
// `datasetKey` is the camelCase dataset name.
export function datasetNumber(target: EventTarget | null, datasetKey: string): number | null {
  let el = target instanceof HTMLElement ? target : null;
  while (el) {
    const raw = el.dataset[datasetKey];
    if (raw !== undefined) {
      const n = Number(raw);
      return Number.isNaN(n) ? null : n;
    }
    el = el.parentElement;
  }
  return null;
}
