// A template handler closing over a v-for/scoped-slot variable (`@click="onCellClick(row, col)"`) cannot be cached by
// Vue's compiler (`hasScopeRef`), so every row/cell allocates a new closure each render, scroll included. Bind a
// stable module-scope `on*FromEvent` function instead and recover row/column from a data-* attribute; the walk up
// `parentElement` covers a listener on a child cell with the index on an ancestor row. `datasetKey` is the camelCase
// dataset name ("row" for `data-row`).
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
