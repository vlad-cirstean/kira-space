<script setup lang="ts">
import KeyValueList from '@theme/components/KeyValueList.vue';
import { FieldDescription } from '@theme/components/ui/field';
import VarText from '@theme/components/VarText.vue';
import type { TextPart } from '@theme/varText';

// Body for a tooltip with several facts: title, label/value rows, closing hint. Never join facts
// with a dash or dot. A row's `parts` and `hintParts` render variable chips; the `title` slot takes
// a toned chip.
defineProps<{
  title?: string;
  rows?: readonly {
    label: string;
    value?: string;
    parts?: readonly TextPart[];
    class?: string;
  }[];
  hint?: string;
  hintParts?: readonly TextPart[];
}>();
</script>

<template>
  <div
    class="flex max-w-80 flex-col gap-1 py-0.5 text-left whitespace-normal"
    data-slot="tooltip-details"
    data-testid="tooltip-details"
  >
    <div
      v-if="title || $slots.title"
      class="font-medium text-fg wrap-anywhere"
      data-testid="tooltip-details-title"
    >
      <slot name="title">{{ title }}</slot>
    </div>
    <KeyValueList v-if="rows?.length" density="compact">
      <div
        v-for="row in rows"
        :key="row.label"
        class="contents"
        data-testid="tooltip-details-row"
        :data-label="row.label"
      >
        <dt>{{ row.label }}</dt>
        <dd class="tabular-nums wrap-anywhere" :class="row.class">
          <VarText v-if="row.parts?.length" :parts="row.parts" />
          <template v-else>{{ row.value }}</template>
        </dd>
      </div>
    </KeyValueList>
    <slot />
    <FieldDescription v-if="hint || hintParts?.length" data-testid="tooltip-details-hint">
      <VarText v-if="hintParts?.length" :parts="hintParts" />
      <template v-else>{{ hint }}</template>
    </FieldDescription>
  </div>
</template>
