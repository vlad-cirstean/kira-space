import { useFocus } from '@vueuse/core';
import { computed, type Ref } from 'vue';

export function useFieldFocus(field: Ref<{ $el?: Element } | null | undefined>): () => void {
  const input = computed<HTMLInputElement | null>(() => {
    const root = field.value?.$el;
    if (root instanceof HTMLInputElement) return root;
    return root?.querySelector('input') ?? null;
  });
  const { focused } = useFocus(input);
  return () => {
    focused.value = true;
  };
}
