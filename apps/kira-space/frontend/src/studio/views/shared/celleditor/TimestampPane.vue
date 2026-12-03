<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Input } from '@theme/components/ui/input';
import { Popover, PopoverAnchor, PopoverContent } from '@theme/components/ui/popover';
import { TooltipDisabledTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useFocus } from '@vueuse/core';
import { computed, nextTick, ref, watch } from 'vue';
import DateTimePicker from '../DateTimePicker.vue';
import { type CellFormat, formatLabel } from './formats';
import TimestampReading from './TimestampReading.vue';
import {
  defaultShapeFor,
  describeTimestamp,
  encodeTimestamp,
  fromEditableText,
  parseTimestamp,
  toEditableText,
} from './timestamp';

// Translate pane for the three timestamp formats, sibling of the hex/base64 decoded pane. Bidirectional and live:
// each keystroke re-encodes into `doc`, and each `doc` change re-renders. Stages nothing itself (`.editor-body`'s
// focusout/Ctrl+Enter rule).
const props = defineProps<{ format: CellFormat; readonly?: boolean }>();
const doc = defineModel<string>('doc', { required: true });

const zone = ref<'local' | 'utc'>('local');
function setZone(v: string): void {
  zone.value = v as 'local' | 'utc';
}
const FIELD_PATTERN = 'YYYY-MM-DD HH:mm:ss';
const zoneOptions = computed(() => [
  {
    value: 'local' as const,
    label: t('studio.cellEditor.timestamp.zoneLocal.label'),
    testid: 'cell-editor-timestamp-zone-local',
  },
  {
    value: 'utc' as const,
    label: t('studio.cellEditor.timestamp.zoneUtc.label'),
    testid: 'cell-editor-timestamp-zone-utc',
  },
]);

const parsed = computed(() => parseTimestamp(props.format, doc.value));
const reading = computed(() => describeTimestamp(props.format, doc.value));

function shapeOrDefault() {
  return (
    parsed.value?.shape ??
    defaultShapeFor(props.format as 'epochSeconds' | 'epochMillis' | 'iso8601')
  );
}

// The field's text is a plain ref, not a computed off `doc`: a keystroke that does not yet parse ("2024-01-1") must
// not be clobbered. Re-synced from `doc`/`zone` on outside changes, only when the text differs, so a round-tripped
// edit never disturbs the caret.
const fieldText = ref('');
function syncFieldFromDoc(): void {
  const p = parsed.value;
  const next = p ? toEditableText(p.date, zone.value, p.shape.fractionDigits) : '';
  if (next !== fieldText.value) fieldText.value = next;
}
watch(() => [doc.value, props.format] as const, syncFieldFromDoc, { immediate: true });
watch(zone, syncFieldFromDoc);

function onFieldInput(text: string): void {
  fieldText.value = text;
  const date = fromEditableText(text, zone.value);
  if (!date) return; // incomplete/invalid mid-typing — wait for more input, emit nothing (D15)
  doc.value = encodeTimestamp(shapeOrDefault(), date);
}

function onPick(date: Date): void {
  doc.value = encodeTimestamp(shapeOrDefault(), date);
}

const calendarOpen = ref(false);
const calendarAnchorRef = ref<HTMLElement | null>(null);
const calendarTriggerEl = ref<{ $el: HTMLElement } | null>(null);
const pickerDate = computed(() => parsed.value?.date ?? new Date());

// The day cell lives in PopoverContent, which reka teleports outside `.editor-body`; `onEditorBlur` stages only when
// focus crosses that subtree. Once the cell is removed on close the browser drops focus with nothing inside to blur
// from, and the pick is silently lost (cell-editor.spec.ts day-pick-then-blur). Returning focus to this trigger
// restores an element inside to blur from.
const { focused: triggerFocused } = useFocus(computed(() => calendarTriggerEl.value?.$el));
watch(calendarOpen, (open) => {
  if (!open) void nextTick().then(() => (triggerFocused.value = true));
});
</script>

<template>
  <div class="flex flex-col" data-testid="cell-editor-timestamp-pane">
    <Alert class="shrink-0" variant="info" icon="clock" data-testid="cell-editor-timestamp">
      <AlertDescription>
        <div class="flex items-center gap-1">
          <template v-if="reading">
            <TimestampReading
              :subtle="zone !== 'local'"
              data-testid="cell-editor-timestamp-local"
              >{{
                reading.local
              }}</TimestampReading
            >
            <span class="text-subtle">·</span>
            <TimestampReading :subtle="zone !== 'utc'" data-testid="cell-editor-timestamp-utc">{{
              reading.utc
            }}</TimestampReading>
            <span class="text-subtle">·</span>
            <TimestampReading subtle data-testid="cell-editor-timestamp-relative">{{
              reading.relative
            }}</TimestampReading>
          </template>
          <TimestampReading v-else subtle data-testid="cell-editor-timestamp-unparseable">{{
            t('studio.cellEditor.timestamp.unparseable.status', { format: formatLabel(format) })
          }}</TimestampReading>
        </div>
      </AlertDescription>
    </Alert>

    <div class="flex items-center gap-1 py-1.5 px-2">
      <SecondaryTabs
        variant="segmented"
        :model-value="zone"
        :items="zoneOptions"
        data-testid="cell-editor-timestamp-zone"
        @update:model-value="(v) => setZone(v)"
      />
      <div class="flex-1 min-w-0">
        <TextTooltip
          :text="t('studio.cellEditor.timestamp.field.tooltip', { format: FIELD_PATTERN })"
        >
          <TooltipDisabledTrigger class="w-full">
            <Input
              :aria-label="t('studio.cellEditor.timestamp.field.label')"
              :model-value="fieldText"
              :disabled="readonly"
              size="kira"
              class="w-full"
              data-testid="cell-editor-timestamp-field"
              @update:model-value="onFieldInput(String($event))"
            />
          </TooltipDisabledTrigger>
        </TextTooltip>
      </div>
      <Popover :open="calendarOpen" @update:open="calendarOpen = $event">
        <span ref="calendarAnchorRef" class="relative shrink-0">
          <TooltipIconButton
            icon="calendar"
            :label="t('studio.common.pickDateTime.tooltip')"
            disabled-trigger
            ref="calendarTriggerEl"
            :disabled="readonly"
            data-testid="cell-editor-timestamp-calendar"
            @click="calendarOpen = !calendarOpen"
          />
          <PopoverAnchor :reference="calendarAnchorRef ?? undefined" />
        </span>
        <PopoverContent
          align="start"
          flush
          class="w-56"
          data-testid="cell-editor-timestamp-calendar-popover"
        >
          <DateTimePicker :model-value="pickerDate" :zone="zone" @update:model-value="onPick" />
        </PopoverContent>
      </Popover>
    </div>
  </div>
</template>
