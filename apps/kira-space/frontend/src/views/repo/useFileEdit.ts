import type { EditContent } from '@shared/domain/repo';
import { useMutation } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { useWindowFocus } from '@vueuse/core';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { isConflict } from '@workbench/bridge/codedError';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed, type Ref, watch } from 'vue';
import { useFileEditStore } from '../../state/fileEdit';
import { useTabsStore } from '../../state/tabs';
import type { FileEditIo } from './fileEditIo';
import type { MonacoModule } from './monaco';
import { EDIT_OPTIONS, READ_OPTIONS } from './useReadonlyFileViewer';

type StandaloneEditor = import('monaco-editor').editor.IStandaloneCodeEditor;
type Model = import('monaco-editor').editor.ITextModel;

export interface FileEditOptions {
  tabId: string;
  /** Element the Save chord is scoped to. */
  root: Ref<HTMLElement | null>;
  /** The file's read and write, null when it has none (a tab without a repository). */
  io: () => FileEditIo | null;
  /**
   * `toggle`: Edit and Done buttons switch the view in and out of edit mode. `always`: the view
   * is writable from the first read and the disk is followed through `diskRead`.
   */
  mode: 'toggle' | 'always';
  /** Toggle mode: markdown files edit as Source, called on entering edit mode. */
  showSource?: () => void;
  /** The buffer text after it left edit mode or followed the disk, feeding the markdown Reading. */
  onText: (text: string) => void;
  /**
   * Blame line numbers stop matching once the text changes: dropped on the first edit, restored
   * once the buffer is clean again. Omitted by views without blame.
   */
  dropBlame?: () => void;
  restoreBlame?: () => void;
  /** The file is gone from disk and the user chose to drop the editor. */
  onGone: () => void;
  /** A save landed. */
  onSaved?: () => void;
}

/**
 * Editing of one mounted file view: option switching, hash-guarded save, discard prompt, disk
 * re-check. State surviving a tab switch lives in `useFileEditStore`.
 */
export function useFileEdit(o: FileEditOptions) {
  const store = useFileEditStore();
  const tabsStore = useTabsStore();
  const confirmDialog = useConfirmDialogStore();
  const readMutation = useMutation({ mutationFn: (io: FileEditIo) => io.read() });
  const writeMutation = useMutation({
    mutationFn: (a: { io: FileEditIo; text: string; baseHash: string }) =>
      a.io.write(a.text, a.baseHash),
  });
  // Always mode: blame stops matching on the first edit and returns once the buffer is clean.
  let blameDropped = false;
  // A buffer replaced from disk is not an edit.
  let syncing = false;

  let editor: StandaloneEditor | null = null;
  const NO_SUGGEST_ACTION = 'kira.noSuggest'; // doubles as the required label; never shown
  let contentSub: { dispose(): void } | null = null;
  let noSuggestSub: { dispose(): void } | null = null;
  const surface = useTaskAction();
  const errorMessage = surface.error;

  const editing = computed(() => store.isEditing(o.tabId));
  const dirty = computed(() => store.isDirty(o.tabId));
  const conflict = computed(() => store.sessions[o.tabId]?.conflict ?? null);
  const saving = computed(() => writeMutation.isPending.value);
  const busy = computed(() => saving.value || readMutation.isPending.value);

  function model(): Model | null {
    return editor?.getModel() ?? null;
  }

  function trackDirty(): void {
    contentSub?.dispose();
    const m = model();
    contentSub =
      m?.onDidChangeContent(() => {
        const s = store.sessions[o.tabId];
        if (!s || syncing) return;
        const now = m.getAlternativeVersionId() !== s.savedVersionId;
        const was = s.dirty;
        store.setDirty(o.tabId, now);
        if (o.mode === 'always' && now && !was) firstEdit();
        if (o.mode === 'always' && !now && was) settled();
      }) ?? null;
  }

  function firstEdit(): void {
    // A preview tab is evicted by the next single-click open, taking the draft.
    tabsStore.promoteTab(o.tabId);
    if (!blameDropped) o.dropBlame?.();
    blameDropped = true;
  }

  function settled(): void {
    if (o.mode !== 'always' || !blameDropped) return;
    blameDropped = false;
    o.restoreBlame?.();
  }

  function failureText(c: EditContent): string {
    switch (c.kind) {
      case 'readOnly':
        return t('common.state.readOnly.status');
      case 'notUtf8':
        return t('space.repo.file.notUtf8.error');
      case 'binary':
        return t('space.repo.view.binaryPreview.empty');
      case 'tooLarge':
        return t('space.repo.view.tooLargePreview.empty');
      default:
        return t('space.repo.view.missing.empty');
    }
  }

  async function readFresh(): Promise<EditContent | null> {
    const io = o.io();
    if (!io) return null;
    try {
      return await readMutation.mutateAsync(io);
    } catch (err) {
      surface.fail(err);
      return null;
    }
  }

  /** Replaces the buffer with `text` as the new clean, saved state. */
  function syncBuffer(text: string, hash: string): void {
    const m = model();
    if (!m) return;
    syncing = true;
    if (m.getValue() !== text) m.setValue(text);
    syncing = false;
    store.markSaved(o.tabId, hash, m.getAlternativeVersionId());
    o.onText(text);
    settled();
  }

  function enterOptions(): void {
    editor?.updateOptions(EDIT_OPTIONS);
    trackDirty();
  }

  /**
   * Called once the editor exists. Toggle mode re-applies edit options when the tab was editing
   * before a tab switch, then re-checks the disk. Always mode begins the session on `fresh`, the
   * mount's read (a session kept across a tab switch follows it as a disk read instead); `null`
   * leaves the view read only.
   */
  function attach(e: StandaloneEditor, mod: MonacoModule, fresh?: EditContent | null): void {
    editor = e;
    // Manual completion (Ctrl+Space, Cmd+I) would open a "No suggestions" widget: a no-op
    // `addAction` shadows it. `addCommand` is global and would pin this closure.
    const { KeyMod, KeyCode } = mod;
    noSuggestSub?.dispose();
    noSuggestSub = e.addAction({
      id: NO_SUGGEST_ACTION,
      label: NO_SUGGEST_ACTION,
      keybindings: [
        KeyMod.CtrlCmd | KeyCode.Space,
        KeyMod.WinCtrl | KeyCode.Space,
        KeyMod.CtrlCmd | KeyCode.KeyI,
      ],
      run: () => {},
    });
    if (o.mode === 'always') {
      if (fresh?.kind !== 'found') return;
      const resumed = store.isEditing(o.tabId);
      if (!resumed) store.begin(o.tabId, fresh.hash, e.getModel()?.getAlternativeVersionId() ?? 0);
      enterOptions();
      if (resumed) diskRead(fresh);
      return;
    }
    if (!store.isEditing(o.tabId)) return;
    enterOptions();
    void checkDisk();
  }

  function detach(): void {
    contentSub?.dispose();
    contentSub = null;
    noSuggestSub?.dispose();
    noSuggestSub = null;
    editor = null;
  }

  async function enter(): Promise<void> {
    surface.reset();
    if (!editor || editing.value || busy.value) return;
    const fresh = await readFresh();
    const m = model();
    if (!fresh || !m) return;
    if (fresh.kind !== 'found') {
      surface.fail(failureText(fresh));
      return;
    }
    if (m.getValue() !== fresh.text) m.setValue(fresh.text);
    // A preview tab is evicted by the next single-click open, taking the draft.
    tabsStore.promoteTab(o.tabId);
    o.showSource?.();
    o.dropBlame?.();
    store.begin(o.tabId, fresh.hash, m.getAlternativeVersionId());
    enterOptions();
    editor.focus();
  }

  function leave(): void {
    contentSub?.dispose();
    contentSub = null;
    editor?.updateOptions(READ_OPTIONS);
    store.end(o.tabId);
    const m = model();
    if (m) o.onText(m.getValue());
    if (o.mode === 'toggle') o.restoreBlame?.();
    else settled();
  }

  async function persist(force: boolean): Promise<void> {
    const io = o.io();
    const m = model();
    const session = store.sessions[o.tabId];
    if (!io || !m || !session || saving.value) return;
    if (!force && !session.dirty) return;
    const versionId = m.getAlternativeVersionId();
    // preserveBOM: Monaco strips a leading BOM from the model; a save would drop it.
    const text = m.getValue(undefined, true);
    surface.reset();
    try {
      const res = await writeMutation.mutateAsync({ io, text, baseHash: session.baseHash });
      store.markSaved(o.tabId, res.hash, versionId);
      // The user may have typed while the write ran.
      const typed = m.getAlternativeVersionId() !== versionId;
      store.setDirty(o.tabId, typed);
      if (!typed) settled();
      o.onSaved?.();
    } catch (err) {
      if (isConflict(err)) {
        const probe = await readFresh();
        store.setConflict(o.tabId, probe?.kind === 'missing' ? 'gone' : 'changed');
        return;
      }
      surface.fail(err);
    }
  }

  const save = () => persist(false);

  /** Takes the file's current hash as the new base, then saves over it. */
  async function overwrite(): Promise<void> {
    const fresh = await readFresh();
    if (!fresh) return;
    if (fresh.kind !== 'found' && fresh.kind !== 'missing') {
      surface.fail(failureText(fresh));
      return;
    }
    const s = store.sessions[o.tabId];
    if (!s) return;
    s.baseHash = fresh.hash;
    s.conflict = null;
    await persist(true);
  }

  /** Discards the buffer for the file on disk, staying in edit mode. */
  async function reload(): Promise<void> {
    const fresh = await readFresh();
    if (!fresh) return;
    if (fresh.kind === 'missing') {
      leave();
      o.onGone();
      return;
    }
    if (fresh.kind !== 'found') {
      surface.fail(failureText(fresh));
      return;
    }
    syncBuffer(fresh.text, fresh.hash);
    surface.reset();
  }

  async function done(): Promise<void> {
    if (!editing.value) return;
    if (!dirty.value) {
      leave();
      return;
    }
    const ok = await confirmDialog.confirm({
      title: t('common.tab.discard.title'),
      message: t('common.tab.discard.body', { count: 1 }),
      confirmLabel: t('common.action.discard.label'),
      tone: 'danger',
    });
    if (!ok) return;
    const fresh = await readFresh();
    if (!fresh) return;
    if (fresh.kind === 'found') {
      syncBuffer(fresh.text, fresh.hash);
      leave();
    } else if (fresh.kind === 'missing') {
      leave();
      o.onGone();
    } else {
      surface.fail(failureText(fresh));
    }
  }

  /**
   * The file may have changed under the editor: a clean buffer follows the disk, a dirty one raises
   * the conflict now, not at Save. A file gone from disk raises it too in toggle mode, and in
   * always mode drops a clean view (a dirty one keeps its draft).
   */
  function diskRead(fresh: EditContent): void {
    const s = store.sessions[o.tabId];
    if (!s) return;
    if (fresh.kind === 'missing') {
      if (o.mode === 'always' && !s.dirty) {
        leave();
        o.onGone();
      } else {
        store.setConflict(o.tabId, 'gone');
      }
    } else if (fresh.kind !== 'found') {
      store.setConflict(o.tabId, 'changed');
    } else if (fresh.hash !== s.baseHash) {
      if (s.dirty) store.setConflict(o.tabId, 'changed');
      else syncBuffer(fresh.text, fresh.hash);
    }
  }

  async function checkDisk(): Promise<void> {
    if (!store.isEditing(o.tabId) || busy.value) return;
    const fresh = await readFresh();
    if (fresh) diskRead(fresh);
  }

  const focused = useWindowFocus();
  watch(focused, (now) => {
    if (now && o.mode === 'toggle') void checkDisk();
  });

  // A window-close Discard hides the page, which keeps its drafts: drop them now. A reload that
  // fails still ends the draft, so the shell's count of unsaved files stays true.
  watch(
    () => store.discardGen,
    async () => {
      if (!dirty.value) return;
      await reload();
      if (dirty.value) leave();
    },
  );

  useShortcut(o.root, ['form.save'], () => void save(), {
    capture: true,
    when: () => store.isEditing(o.tabId),
  });

  return {
    editing,
    dirty,
    conflict,
    saving,
    busy,
    errorMessage,
    attach,
    detach,
    diskRead,
    enter,
    save,
    done,
    reload,
    overwrite,
  };
}
