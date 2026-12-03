// Maps a cell's boolean state flags (null, numeric, selection, staged edit, foreign key) to the CSS class names grid, console and stream views render.
// Names stay verbatim (Playwright asserts `.pending-edit`, `.cell-null`); omitted or false flags are left off.
export interface CellClassFlags {
  alignRight?: boolean;
  isNull?: boolean;
  selected?: boolean;
  searchMatch?: boolean;
  searchMatchCurrent?: boolean;
  pendingEdit?: boolean;
  fk?: boolean;
  hasNav?: boolean;
}

const FLAG_CLASS_NAMES: { [K in keyof CellClassFlags]-?: string } = {
  alignRight: 'align-right',
  isNull: 'null',
  selected: 'selected',
  searchMatch: 'search-match',
  searchMatchCurrent: 'search-match-current',
  pendingEdit: 'pending-edit',
  fk: 'fk',
  hasNav: 'has-nav',
};

function cellClass(flags: CellClassFlags): Record<string, boolean> {
  const out: Record<string, boolean> = {};
  for (const key of Object.keys(FLAG_CLASS_NAMES) as (keyof CellClassFlags)[]) {
    if (flags[key]) out[FLAG_CLASS_NAMES[key]] = true;
  }
  return out;
}

/** {@link cellClass}'s keys as an array, for `setCellCssStyles` and one-off class lookups that want a lone class name. */
export function classesFrom(flags: CellClassFlags): string[] {
  return Object.keys(cellClass(flags));
}
