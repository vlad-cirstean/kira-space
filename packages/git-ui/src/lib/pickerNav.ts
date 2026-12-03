import type { InjectionKey } from 'vue';

/** A child list calls it before a right-click menu opens (focus-only lists take focus
 * first). */
export const PICKER_FOCUS_ROW: InjectionKey<(rowId: string) => void> = Symbol('pickerFocusRow');
