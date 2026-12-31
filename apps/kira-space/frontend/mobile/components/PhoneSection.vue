<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { CollapsibleTrigger } from '@theme/components/ui/collapsible';

// A headed part of a phone screen. `collapsible` sits inside a `Collapsible`, which owns the state.
defineProps<{
  label: string;
  count?: number;
  collapsible?: boolean;
  expanded?: boolean;
  headingTestid?: string;
}>();
</script>

<template>
  <section class="flex flex-col">
    <div class="px-1.5 pt-3">
      <CollapsibleTrigger v-if="collapsible" as-child>
        <SectionHeading
          collapsible
          class="min-h-touch"
          :label="label"
          :count="count"
          :expanded="expanded"
          :data-testid="headingTestid"
        />
      </CollapsibleTrigger>
      <SectionHeading v-else :label="label" :count="count" :data-testid="headingTestid">
        <template v-if="$slots.actions" #default><slot name="actions" /></template>
      </SectionHeading>
    </div>
    <slot />
  </section>
</template>
