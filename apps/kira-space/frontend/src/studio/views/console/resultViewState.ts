import type { ProofViewState } from '@shared/domain/proof';

/**
 * What a result pane saves and restores: scroll offsets, highlighted cell or row, expanded
 * documents, column widths. Callers opt in via `viewState`.
 */
export type ResultViewState = Omit<ProofViewState, 'queryScrollTop'>;

/** The state of a pane nobody has scrolled or clicked yet. */
export const EMPTY_RESULT_VIEW_STATE: ResultViewState = Object.freeze({
  resultScrollTop: 0,
  resultScrollLeft: 0,
  selection: null,
  selectedRow: null,
  expanded: [],
  columnWidths: {},
});
