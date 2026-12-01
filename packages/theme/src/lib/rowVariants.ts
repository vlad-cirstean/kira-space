import type { VariantProps } from 'class-variance-authority';
import { cva } from 'class-variance-authority';
import { BAND_INTERACTIVE } from '../bandClasses';

// P262 §2.7: the one row recipe for side panels, pickers and in-dialog navs. `menu` is git-ui's
// popover-picker row; `tree` single-line, `double` two-line; `nav` is the SettingsShell nav item.
export const rowVariants = cva('', {
  variants: {
    layout: {
      menu: 'flex items-center text-fg whitespace-nowrap focus-visible:outline-none h-control gap-1.5 rounded-kira-sm px-1.5 text-kira-md cursor-default focus-visible:bg-field',
      tree: 'relative flex items-center gap-1 min-h-row pr-1.5 text-kira-md whitespace-nowrap select-none cursor-default outline-none focus-visible:focus-ring',
      double:
        'relative flex items-start gap-1 min-h-row py-1 pr-1.5 text-kira-md whitespace-nowrap select-none cursor-default outline-none focus-visible:focus-ring',
      nav: 'h-control-lg px-2 rounded-kira-sm text-kira-md',
    },
    selected: { true: '', false: '' },
    // On a hue band (--band, colour.ts): the row takes the band instead of the neutral grounds.
    banded: { true: '', false: '' },
    muted: { true: 'text-muted-foreground', false: '' },
    disabled: { true: 'opacity-50 cursor-default', false: '' },
    danger: { true: 'text-error', false: '' },
    data: { true: 'text-graph-md', false: '' },
  },
  compoundVariants: [
    { layout: 'menu', selected: false, banded: false, class: 'hover:bg-field' },
    { layout: 'menu', selected: false, banded: true, class: BAND_INTERACTIVE },
    { layout: 'menu', selected: true, class: 'bg-field' },
    { layout: ['tree', 'double'], selected: false, banded: false, class: 'hover:bg-field' },
    { layout: ['tree', 'double'], selected: false, banded: true, class: BAND_INTERACTIVE },
    { layout: ['tree', 'double'], selected: true, banded: false, class: 'bg-select text-fg' },
    {
      layout: ['tree', 'double'],
      selected: true,
      banded: true,
      class: 'bg-(--band-hover) ring-1 ring-inset ring-fg text-fg',
    },
    { layout: ['tree', 'double'], selected: false, muted: false, class: 'text-fg' },
    { layout: 'nav', selected: true, banded: false, class: 'bg-select text-fg' },
    {
      layout: 'nav',
      selected: true,
      banded: true,
      class: 'bg-(--band-hover) ring-1 ring-inset ring-fg text-fg',
    },
    {
      layout: 'nav',
      selected: false,
      banded: false,
      class: 'bg-transparent text-muted-foreground hover:bg-field',
    },
    {
      layout: 'nav',
      selected: false,
      banded: true,
      class: `text-muted-foreground ${BAND_INTERACTIVE}`,
    },
    { disabled: true, class: 'hover:bg-transparent' },
  ],
  defaultVariants: {
    layout: 'menu',
    selected: false,
    banded: false,
    muted: false,
    disabled: false,
    danger: false,
    data: false,
  },
});

export type RowVariants = VariantProps<typeof rowVariants>;

/** Row actions that appear on hover or keyboard focus of a `group` row. */
export const rowActions = 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100';

/** Secondary row text: sizes, times, counts. */
export const rowMeta = 'text-kira-sm text-muted-foreground tabular-nums';

/** Row indent: depth 0 lines up with `PanelHeader`/`SectionHeading` `px-1.5` (6px). */
export function rowIndent(depth: number): { paddingLeft: string } {
  return { paddingLeft: `${6 + depth * 14}px` };
}
