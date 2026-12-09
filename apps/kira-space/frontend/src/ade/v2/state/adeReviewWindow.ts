import { usePersistedState } from '@workbench/behaviour/persisted';
import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { ReviewWindowTarget } from '../wire';

// Target is set at boot and again when the backend's changes (branch spelling, base, worktree); a
// window with a target is a review window.
export const useAdeReviewWindowStore = defineStore('adeReviewWindow', () => {
  const target = ref<ReviewWindowTarget | null>(null);
  // Bumped on a changed target: the window remounts, every pane then reads the new one.
  const epoch = ref(0);
  function replaceTarget(next: ReviewWindowTarget): void {
    target.value = next;
    epoch.value += 1;
  }

  const rightTab = ref<'workflow' | 'ask' | null>(null);

  // Off until opened; per device like pane widths, since review windows are not restored.
  const agentPanelVisible = usePersistedState('kira.ade.review.agentPanel', false);
  function toggleAgentPanel(): void {
    agentPanelVisible.value = !agentPanelVisible.value;
  }

  return { target, epoch, replaceTarget, rightTab, agentPanelVisible, toggleAgentPanel };
});
