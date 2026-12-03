import { computed, type MaybeRefOrGetter, type Ref, ref, toValue } from 'vue';

/** Shows a long list `step` rows at a time; `hiddenCount` feeds `ShowMoreButton`. Pass a `cap` ref
 * to outlive the component. */
export function useCappedList<T>(
  rows: MaybeRefOrGetter<readonly T[]>,
  step: number,
  cap: Ref<number> = ref(step),
) {
  const visible = computed(() => toValue(rows).slice(0, cap.value));
  const hiddenCount = computed(() => Math.max(0, toValue(rows).length - cap.value));
  function showMore(): void {
    cap.value += step;
  }
  function reset(): void {
    cap.value = step;
  }
  return { visible, hiddenCount, showMore, reset, step };
}
