import { t } from '@theme/i18n';
import { formatBytes } from '@workbench/behaviour/format';
import { type ComputedRef, computed, type Ref, ref } from 'vue';
import type { BeautifyMode, BeautifyResult } from '../../beautify';
import { reasonText } from './reasonText';

export interface EditBufferOptions {
  original: () => string;
  /** `null` when the surface has no lossless formatter for the value. */
  beautifier: () => ((text: string, mode: BeautifyMode) => BeautifyResult) | null;
  /** For surfaces that must also un-stage on Revert (the grid's pending set). */
  onRevert?: () => void;
}

export interface EditBuffer {
  doc: Ref<string>;
  isDirty: ComputedRef<boolean>;
  byteLabel: ComputedRef<string>;
  formatted: ComputedRef<'none' | 'indented' | 'compact'>;
  beautifyFailure: Ref<string | null>;
  canBeautify: ComputedRef<boolean>;
  applyBeautify(mode: BeautifyMode): void;
  reset(): void;
  /**
   * Re-seeds from `original()` without `onRevert`: a fresh publication, not an undo. The caller
   * dedupes target changes; see CellEditorView.vue's `cellKey` watch.
   */
  reseed(): void;
  /** Writes only when the candidate differs. */
  writeDoc(next: string): boolean;
}

const byteEncoder = new TextEncoder();

/** Dirty/beautify/bytes/revert state machine shared by the cell and document editors. */
export function useEditBuffer(opts: EditBufferOptions): EditBuffer {
  const doc = ref(opts.original());
  const formattedMode = ref<BeautifyMode>('indented');
  const formattedForDoc = ref<string | null>(null);
  const beautifyFailure = ref<string | null>(null);

  const isDirty = computed(() => doc.value !== opts.original());
  const byteLabel = computed(() => formatBytes(byteEncoder.encode(doc.value).length));
  const canBeautify = computed(() => opts.beautifier() !== null);
  // `formattedForDoc` reads 'indented'/'compact' only while the buffer equals the last
  // applyBeautify output, else 'none', so no site clears a flag.
  const formatted = computed<'none' | 'indented' | 'compact'>(() =>
    formattedForDoc.value !== null && formattedForDoc.value === doc.value
      ? formattedMode.value
      : 'none',
  );

  function writeDoc(next: string): boolean {
    if (next === doc.value) return false;
    doc.value = next;
    return true;
  }

  // Acts on the buffer, not the stored value: beautifying a hand-edit formats it.
  function applyBeautify(mode: BeautifyMode): void {
    const fn = opts.beautifier();
    if (!fn) return;
    const result = fn(doc.value, mode);
    if (result.ok) {
      formattedMode.value = mode;
      formattedForDoc.value = result.text;
      doc.value = result.text;
      beautifyFailure.value = null;
    } else {
      // A failed beautify leaves the buffer and `formatted` alone.
      beautifyFailure.value = result.reason
        ? reasonText(result.reason)
        : t('studio.beautify.failed.error');
    }
  }

  function reset(): void {
    doc.value = opts.original();
    formattedForDoc.value = null;
    beautifyFailure.value = null;
    opts.onRevert?.();
  }

  function reseed(): void {
    doc.value = opts.original();
    formattedForDoc.value = null;
    beautifyFailure.value = null;
  }

  return {
    doc,
    isDirty,
    byteLabel,
    formatted,
    beautifyFailure,
    canBeautify,
    applyBeautify,
    reset,
    reseed,
    writeDoc,
  };
}
