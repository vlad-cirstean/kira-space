<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { type StatusTone, TONE_GLYPH, TONE_TEXT, toolbarTone } from '@theme/lib/statusTone';

// The note of one flag, in the notes column of its line (column 2 of the line's subgrid, so every note of a card
// shares one left edge). Text stays muted, only the glyph carries the tone. Below the `@xl` width of the nearest
// `@container` the text hides and a popover trigger takes its place; one root is always `display: none`.
defineProps<{ text: string; tone: StatusTone; prefix: string }>();

const glyphTone = (tone: StatusTone): string =>
  tone === 'info' || tone === 'neutral' ? 'text-muted-foreground' : TONE_TEXT[tone];
</script>

<template>
  <span
    class="col-start-2 flex min-w-0 justify-self-stretch items-start gap-1 pl-4 font-ui text-kira-sm text-muted-foreground @max-xl:hidden"
    :data-testid="`${prefix}-field-note`"
    :data-tone="tone"
  >
    <CodiconIcon
      :name="TONE_GLYPH[tone]"
      :size="12"
      class="mt-0.5 shrink-0"
      :class="glyphTone(tone)"
    />
    <span>{{ text }}</span>
  </span>
  <Popover>
    <PopoverTrigger as-child>
      <Button
        variant="toolbar"
        size="kira-icon"
        class="col-start-2 size-5 shrink-0 justify-self-start @xl:hidden"
        :aria-label="t('studio.dbMcp.approval.exec.note.label')"
        :data-testid="`${prefix}-note-trigger`"
        :data-tone="toolbarTone(tone)"
      >
        <CodiconIcon :name="TONE_GLYPH[tone]" :size="12" />
      </Button>
    </PopoverTrigger>
    <PopoverContent class="max-w-xs text-kira-sm" :data-testid="`${prefix}-note-popover`">
      {{ text }}
    </PopoverContent>
  </Popover>
</template>
