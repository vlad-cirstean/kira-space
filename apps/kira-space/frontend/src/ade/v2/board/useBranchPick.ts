import { whenever } from '@vueuse/core';
import { type MenuItem, useContextMenuStore } from '@workbench/state/contextMenu';
import { nextTick } from 'vue';

export interface BranchPickChoice {
  branchId: string;
  label: string;
  disabled?: boolean;
  hint?: Extract<MenuItem, { type: 'item' }>['hint'];
}

export function refocus(el: HTMLElement | null): void {
  if (el?.isConnected) el.focus({ preventScroll: true });
}

/**
 * Title-button branch choice: one choice runs at once, several open a menu under `anchor`. Focus
 * returns to the anchor when the menu closes.
 */
export function useBranchPick() {
  const contextMenu = useContextMenuStore();

  return function pick(
    choices: readonly BranchPickChoice[],
    opts: {
      header: string;
      idPrefix: string;
      anchor: HTMLElement | null;
      run: (branchId: string) => void;
    },
  ): void {
    const { anchor } = opts;
    if (choices.length === 0) return;
    if (choices.length === 1) {
      if (!choices[0].disabled) opts.run(choices[0].branchId);
      return;
    }
    const items: MenuItem[] = [
      { type: 'label', label: opts.header },
      ...choices.map(
        (c): MenuItem => ({
          type: 'item',
          id: `${opts.idPrefix}${c.branchId}`,
          label: c.label,
          disabled: c.disabled,
          hint: c.hint,
          run: () => opts.run(c.branchId),
        }),
      ),
    ];
    if (anchor) contextMenu.openContextMenuFor(anchor, items);
    else contextMenu.openContextMenuAt(0, 0, items);
    // Keep the hover cluster shown while the menu covers the pointer, so focus can return: a
    // hidden anchor takes none, hence unpin only after refocusing.
    anchor?.setAttribute('data-pinned', '');
    whenever(
      () => !contextMenu.open,
      async () => {
        await nextTick();
        refocus(anchor);
        anchor?.removeAttribute('data-pinned');
      },
      { once: true },
    );
  };
}
