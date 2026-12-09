import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { type Ref, ref, watch } from 'vue';
import type { PortResult } from './types';

interface Previewed {
  token: string;
}

interface Options<P extends Previewed> {
  open: Ref<boolean>;
  fetch: () => Promise<P>;
  cancel: (token: string) => void;
  // Seeds the dialog's selection from a fresh preview.
  onLoaded: (p: P) => void;
}

// Shared preview lifecycle of the export and import dialogs: a preview is single use, loaded on
// open and released on close.
export function usePortPreview<P extends Previewed>(opts: Options<P>) {
  const preview = ref<P | null>(null) as Ref<P | null>;
  const result = ref<PortResult | null>(null);
  const surface = useTaskAction();

  // Bumped by each load and each close: a preview landing for an older one is cancelled,
  // not kept.
  let generation = 0;

  async function load(): Promise<void> {
    result.value = null;
    const mine = ++generation;
    await surface.run(async () => {
      try {
        const p = await opts.fetch();
        if (mine !== generation) {
          opts.cancel(p.token);
          return;
        }
        preview.value = p;
        opts.onLoaded(p);
      } catch (err) {
        preview.value = null;
        throw err;
      }
    });
  }

  // Dropping an unapplied preview frees the server's copy.
  function release(): void {
    generation++;
    const token = preview.value?.token;
    if (token && result.value === null) opts.cancel(token);
    preview.value = null;
  }

  watch(opts.open, (isOpen) => {
    if (isOpen) void load();
    else release();
  });

  async function commit(apply: (token: string) => Promise<PortResult>): Promise<void> {
    if (!preview.value) return;
    const token = preview.value.token;
    await surface.run(async () => {
      result.value = await apply(token);
      preview.value = null;
    });
  }

  return { preview, result, error: surface.error, load, commit };
}
