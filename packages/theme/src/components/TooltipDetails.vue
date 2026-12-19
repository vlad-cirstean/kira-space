<script setup lang="ts">
import KeyValueList from '@theme/components/KeyValueList.vue';
import { FieldDescription } from '@theme/components/ui/field';
import { Separator } from '@theme/components/ui/separator';
import VarText from '@theme/components/VarText.vue';
import type { TextPart } from '@theme/varText';
import { computed, useSlots } from 'vue';

// Body for a tooltip with several facts: title (with optional aside and subtitle), separator,
// label/value rows, closing hint. Never join facts with a dash or dot. A row's `parts`, `noteParts`
// and `hintParts` render variable chips; the `title` slot takes a toned chip, `title-aside` sits
// after the title, `row-<key>` replaces one value cell. A row with an empty `label` continues the
// row above.
const props = defineProps<{
  title?: string;
  subtitle?: string;
  testid?: string;
  rows?: readonly {
    label: string;
    key?: string;
    value?: string;
    parts?: readonly TextPart[];
    note?: string;
    noteParts?: readonly TextPart[];
    class?: string;
    testid?: string;
    noteTestid?: string;
    part?: string;
  }[];
  hint?: string;
  hintParts?: readonly TextPart[];
}>();
const slots = useSlots();
const hasHead = computed(
  () => !!(props.title || props.subtitle || slots.title || slots['title-aside']),
);
const hasRows = computed(() => !!props.rows?.length);
</script>

<template>
  <div
    class="flex w-max max-w-full flex-col gap-1.5 text-left whitespace-normal"
    data-slot="tooltip-details"
    :data-testid="testid ?? 'tooltip-details'"
  >
    <div v-if="hasHead" class="flex flex-col gap-0.5">
      <div
        v-if="title || $slots.title || $slots['title-aside']"
        class="flex flex-wrap items-baseline gap-x-1.5 gap-y-1"
      >
        <span
          v-if="title || $slots.title"
          class="font-medium text-fg wrap-anywhere"
          data-testid="tooltip-details-title"
        >
          <slot name="title">{{ title }}</slot>
        </span>
        <slot name="title-aside" />
      </div>
      <div v-if="subtitle" class="text-kira-sm text-muted-foreground wrap-anywhere">{{
        subtitle
      }}</div>
    </div>
    <Separator v-if="hasHead && hasRows" />
    <KeyValueList v-if="hasRows" density="compact">
      <div
        v-for="(row, index) in rows"
        :key="row.key ?? `${row.label}-${index}`"
        class="contents"
        data-testid="tooltip-details-row"
        :data-label="row.label"
      >
        <dt class="py-0.5">{{ row.label }}</dt>
        <dd
          class="py-0.5 tabular-nums wrap-anywhere"
          :class="row.class"
          :data-testid="row.testid"
          :data-part="row.part"
        >
          <slot :name="`row-${row.key}`" :row="row">
            <VarText v-if="row.parts?.length" :parts="row.parts" />
            <template v-else>{{ row.value }}</template>
          </slot>
          <span
            v-if="row.note || row.noteParts?.length"
            class="block text-muted-foreground"
            :data-testid="row.noteTestid"
          >
            <VarText v-if="row.noteParts?.length" :parts="row.noteParts" />
            <template v-else>{{ row.note }}</template>
          </span>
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
