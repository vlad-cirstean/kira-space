import {
  defaultLayout,
  defaultPanelSizes,
  type Layout,
  type LayoutPatch,
  type PanelSizes,
} from '@shared/domain/layout';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { rehydrator } from '@workbench/state/hydrateThenSubscribe';
import { defineStore } from 'pinia';
import { reactive, ref, toRefs } from 'vue';
import { control } from '../bridge/control';

// Space-only leaf (`panel.ade.width`): the shared Layout schema carries only panels both apps use.
type AdeLayoutPatch = LayoutPatch & { panel?: { ade?: { width?: number } } };
type AdeLayoutSlice = { panel: { ade?: { width?: number } } };

// mergePatch always builds every branch; empty ones carry no change, so the wire patch keeps only
// the leaves written.
function withoutEmpty<T extends object>(value: T): T {
  const kept: Record<string, unknown> = {};
  for (const [key, leaf] of Object.entries(value)) {
    const next = leaf && typeof leaf === 'object' ? withoutEmpty(leaf) : leaf;
    if (next && typeof next === 'object' && Object.keys(next).length === 0) continue;
    kept[key] = next;
  }
  return kept as T;
}

export const useLayoutStore = defineStore('layout', () => {
  const state = reactive<Layout>(structuredClone(defaultLayout));
  /** ADE panel width; 0 = list at 400px. */
  const adeWidth = ref(0);

  let pendingPatch: AdeLayoutPatch = {};
  // flushWrite reads/clears the accumulated pendingPatch at fire time.
  const flushWrite = useDebounceFn(() => {
    const toSend = pendingPatch;
    pendingPatch = {};
    fireAndForget(control.layoutSet(withoutEmpty(toSend) as LayoutPatch), 'layout');
  }, TIMING.persist);

  // applyRemote assigns a layout into local state without re-emitting `layoutSet`; layout is
  // app-wide.
  function applyRemote(layout: Layout): void {
    Object.assign(state.panel.project, layout.panel.project);
    Object.assign(state.panel.operations, layout.panel.operations);
    Object.assign(state.panel.cellEditor, layout.panel.cellEditor);
    for (const [mode, sizes] of Object.entries(layout.modes ?? {})) {
      const entry = modeEntry(mode);
      Object.assign(entry.project, sizes.project);
      Object.assign(entry.operations, sizes.operations);
    }
    adeWidth.value = (layout as unknown as AdeLayoutSlice).panel.ade?.width ?? 0;
    // Go echoes `layoutChanged` to the sender; mid-resize the echo can land over a newer
    // `pendingPatch`, so local wins.
    applyLocal(pendingPatch);
  }

  const hydrateLayout = rehydrator({
    snapshot: () => control.layoutGetAll(),
    subscribe: (cb) => control.onLayoutChanged(cb),
    apply: applyRemote,
  });

  function modeEntry(mode: string): PanelSizes {
    state.modes[mode] ??= structuredClone(defaultPanelSizes);
    return state.modes[mode];
  }

  // Panel sizes are per module; a never-saved mode falls back to defaults.
  function sizesFor(mode: string): PanelSizes {
    return state.modes[mode] ?? defaultPanelSizes;
  }

  function mergeModes(a: LayoutPatch['modes'], b: LayoutPatch['modes']): LayoutPatch['modes'] {
    const merged: NonNullable<LayoutPatch['modes']> = {};
    for (const mode of new Set([...Object.keys(a ?? {}), ...Object.keys(b ?? {})])) {
      merged[mode] = {
        project: { ...a?.[mode]?.project, ...b?.[mode]?.project },
        operations: { ...a?.[mode]?.operations, ...b?.[mode]?.operations },
      };
    }
    return merged;
  }

  function mergePatch(a: AdeLayoutPatch, b: AdeLayoutPatch): AdeLayoutPatch {
    return {
      modes: mergeModes(a.modes, b.modes),
      panel: {
        project: { ...a.panel?.project, ...b.panel?.project },
        operations: { ...a.panel?.operations, ...b.panel?.operations },
        cellEditor: { ...a.panel?.cellEditor, ...b.panel?.cellEditor },
        ade: { ...a.panel?.ade, ...b.panel?.ade },
      },
    };
  }

  function applyLocal(patch: AdeLayoutPatch): void {
    if (patch.panel?.ade?.width !== undefined) adeWidth.value = patch.panel.ade.width;
    Object.assign(state.panel.project, patch.panel?.project);
    Object.assign(state.panel.operations, patch.panel?.operations);
    Object.assign(state.panel.cellEditor, patch.panel?.cellEditor);
    for (const [mode, sizes] of Object.entries(patch.modes ?? {})) {
      const entry = modeEntry(mode);
      Object.assign(entry.project, sizes.project);
      Object.assign(entry.operations, sizes.operations);
    }
  }

  function patchLayout(patch: AdeLayoutPatch): void {
    applyLocal(patch);
    pendingPatch = mergePatch(pendingPatch, patch);
    void flushWrite();
  }

  function toggleProjectPanel(): void {
    patchLayout({ panel: { project: { visible: !state.panel.project.visible } } });
  }

  // Panel resize handle (`@resize`), only call site, so always a real drag; sets widthUserSet so
  // ensureReviewPanelWidth never widens a user-sized panel.
  function setProjectWidth(mode: string, width: number): void {
    patchLayout({ modes: { [mode]: { project: { width, widthUserSet: true } } } });
  }

  /**
   * First-activation widen when the user never resized and width is below `minWidth`; leaves
   * widthUserSet alone.
   */
  function ensureReviewPanelWidth(mode: string, minWidth: number): void {
    const { project } = sizesFor(mode);
    if (project.widthUserSet || project.width >= minWidth) return;
    patchLayout({ modes: { [mode]: { project: { width: minWidth } } } });
  }

  function toggleOperationsPanel(): void {
    patchLayout({ panel: { operations: { visible: !state.panel.operations.visible } } });
  }
  function showOperationsPanel(): void {
    if (!state.panel.operations.visible) toggleOperationsPanel();
  }
  function setOperationsHeight(mode: string, height: number): void {
    patchLayout({ modes: { [mode]: { operations: { height } } } });
  }

  function setCellEditorHeight(height: number): void {
    patchLayout({ panel: { cellEditor: { height } } });
  }

  function setAdeWidth(width: number): void {
    patchLayout({ panel: { ade: { width } } });
  }

  return {
    ...toRefs(state),
    adeWidth,
    setAdeWidth,
    hydrateLayout,
    sizesFor,
    toggleProjectPanel,
    setProjectWidth,
    ensureReviewPanelWidth,
    toggleOperationsPanel,
    showOperationsPanel,
    setOperationsHeight,
    setCellEditorHeight,
  };
});
