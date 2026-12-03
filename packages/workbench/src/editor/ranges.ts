// Source shape of a range highlight: `(doc) => RangeHighlight[]`; MonacoHost's `repaintRanges`
// rebuilds Monaco decorations from it.
export interface RangeHighlight {
  from: number;
  to: number;
  class: string;
}
