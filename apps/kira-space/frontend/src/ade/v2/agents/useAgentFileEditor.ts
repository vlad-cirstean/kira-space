import { useGuardedDraft } from '@workbench/behaviour/guardedDraft';
import { computed, onBeforeUnmount, type Ref, watch } from 'vue';
import { useAdeAgentsUiStore } from '../state/adeAgentsUi';

interface FileView {
  text: string;
  hash: string;
  maxBytes: number;
}

// What a file pane renders; context and settings views both satisfy it.
export interface AgentFileView extends FileView {
  exists: boolean;
  editable: boolean;
  problem: { line: number; message: string } | null;
  lastGood: boolean;
}

interface SaveArgs {
  text: string;
  baseHash: string;
}

// The draft is the source while unsaved; Save sends the hash it was edited from, and a file changed
// elsewhere is refused.
export function useAgentFileEditor<V extends FileView>(
  query: { data: Ref<V | undefined>; refetch: () => Promise<{ data: V | undefined }> },
  save: { mutateAsync: (args: SaveArgs) => Promise<V> },
) {
  const agentsUi = useAdeAgentsUiStore();

  const view = computed(() => query.data.value);
  const core = useGuardedDraft<string>({
    initial: '',
    source: () => (view.value ? { value: view.value.text, hash: view.value.hash } : undefined),
    refetch: async () => {
      const v = (await query.refetch()).data;
      return v ? { value: v.text, hash: v.hash } : undefined;
    },
    write: (text, baseHash) => save.mutateAsync({ text, baseHash }),
  });
  const { draft, dirty } = core;
  const bytes = computed(() => new TextEncoder().encode(draft.value).length);
  const over = computed(() => view.value !== undefined && bytes.value > view.value.maxBytes);

  watch(dirty, (v) => {
    agentsUi.dirty = v;
  });
  onBeforeUnmount(() => {
    agentsUi.dirty = false;
  });

  // An over-cap file is invalid (agents keep the last good one), so no save path writes it.
  const canSave = computed(() => core.canSave.value && !over.value);

  async function saveNow(): Promise<void> {
    if (over.value) return;
    await core.save();
  }

  async function overwrite(): Promise<void> {
    if (!over.value) await core.overwrite();
  }

  function onInput(v: string | number): void {
    core.edit(String(v));
  }

  return {
    view,
    draft,
    dirty,
    saving: core.saving,
    saveError: core.saveError,
    conflict: core.conflict,
    bytes,
    over,
    canSave,
    saveNow,
    discard: core.discard,
    reload: core.reload,
    overwrite,
    onInput,
  };
}
