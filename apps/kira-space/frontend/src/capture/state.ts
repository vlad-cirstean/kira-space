import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { CaptureItem } from './wire';

// A window with an item is a capture popup.
export const useCaptureWindowStore = defineStore('captureWindow', () => {
  const item = ref<CaptureItem | null>(null);
  return { item };
});
