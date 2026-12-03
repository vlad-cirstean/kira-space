// A template handler closing over a v-for variable cannot be cached by Vue. Bind a module-scope
// `on*FromEvent` and read row/column from data-*.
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
