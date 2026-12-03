import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';

// Dynamic-values reference dialog open state: read-only, global, not per tab.
export interface DynamicValuesDialogState {
  open: boolean;
}

export const useDynamicValuesStore = defineStore('dynamicValues', () => {
  const state = reactive<DynamicValuesDialogState>({ open: false });

  function openDynamicValuesDialog(): void {
    state.open = true;
  }

  function closeDynamicValuesDialog(): void {
    state.open = false;
  }

  return { ...toRefs(state), openDynamicValuesDialog, closeDynamicValuesDialog };
});
