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

  return { target, epoch, replaceTarget };
});
