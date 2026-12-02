<script setup lang="ts">
import type { ExecField } from '@shared/domain/dbmcp';
import CodiconIcon from '@theme/CodiconIcon.vue';
import ClampedContent from '@theme/components/ClampedContent.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { type StatusTone, TONE_BADGE, TONE_GLYPH, TONE_TEXT } from '@theme/lib/statusTone';
import ApprovalDetailItem from '@workbench/approvals/ApprovalDetailItem.vue';
import ApprovalDetails from '@workbench/approvals/ApprovalDetails.vue';
import { computed } from 'vue';
import ExecValue from './ExecValue.vue';
import { actionIcon, EFFECT_TONE, type ExecEffect, fieldIcon } from './execGlyphs';

// What a command does, as a card: a headline (action icon and verb, then what it acts on), one labelled row per
// other concern with a leading icon, and one Options row of pills for the flags that are on. A note shows under
// what it explains, led by a glyph in its tone. The highlighted command lives only in the raw disclosure.
const props = defineProps<{ fields: readonly ExecField[]; prefix: string; effect: ExecEffect }>();

const hasParts = (f: ExecField): boolean => f.values.some((v) => v.parts.length > 0);
const action = computed(() => props.fields.find((f) => f.group === 'action'));
const actionWords = computed(() => action.value?.values[0]?.parts.map((p) => p.text) ?? []);
const subjects = computed(() => props.fields.filter((f) => f.group === 'subject'));
const hasHeadline = computed(() => action.value !== undefined || subjects.value.length > 0);
const rest = computed(() =>
  props.fields.filter((f) => f.group !== 'action' && f.group !== 'subject'),
);
const rows = computed(() => rest.value.filter(hasParts));
const options = computed(() => rest.value.filter((f) => !hasParts(f)));

const TONE_RANK: Record<StatusTone, number> = { neutral: 0, info: 0, ok: 1, warn: 2, error: 3 };
// The worst tone of a field's values: it colours the row's icon and an option's pill.
const toneOf = (f: ExecField): StatusTone =>
  f.values.reduce<StatusTone>(
    (worst, v) => (TONE_RANK[v.tone] > TONE_RANK[worst] ? v.tone : worst),
    'neutral',
  );

// A note equal to the previous value's note in the same field shows once.
const hints = (f: ExecField): { note: string; tone: StatusTone }[] =>
  f.values
    .filter((v, i) => v.note !== '' && v.note !== f.values[i - 1]?.note)
    .map((v) => ({ note: v.note, tone: v.tone }));
const hintText = (tone: StatusTone): string =>
  tone === 'warn' || tone === 'error' ? TONE_TEXT[tone] : 'text-muted-foreground';
const hintGlyph = (tone: StatusTone): string => (tone === 'ok' ? 'text-ok' : '');
</script>

<template>
  <div class="flex flex-col gap-2" :data-testid="`${prefix}-fields`">
    <div
      v-if="hasHeadline"
      class="flex flex-wrap items-center gap-x-3 gap-y-1"
      :data-testid="`${prefix}-headline`"
    >
      <span
        v-if="action"
        class="inline-flex items-center gap-1.5"
        :data-testid="`${prefix}-field-action`"
        :data-tone="EFFECT_TONE[effect]"
      >
        <span class="sr-only">{{ action.label }}</span>
        <CodiconIcon
          :name="actionIcon(actionWords, effect)"
          :size="16"
          class="shrink-0"
          :class="TONE_TEXT[EFFECT_TONE[effect]]"
        />
        <span class="font-data text-kira-lg font-medium text-fg">{{ actionWords.join(' ') }}</span>
      </span>
      <span
        v-for="f in subjects"
        :key="f.field"
        class="inline-flex min-w-0 flex-wrap items-center gap-1.5"
        :data-testid="`${prefix}-field-${f.field}`"
      >
        <span class="sr-only">{{ f.label }}</span>
        <CodiconIcon
          v-if="f.shape !== 'kind'"
          :name="fieldIcon(f.field, f.shape, actionWords, false)"
          :size="13"
          class="shrink-0 text-muted-foreground"
        />
        <ExecValue
          v-for="(v, i) in f.values"
          :key="i"
          :value="v"
          :shape="f.shape"
          :field-id="f.field"
        />
      </span>
    </div>
    <ApprovalDetails v-if="rows.length || options.length">
      <ApprovalDetailItem
        v-for="f in rows"
        :key="f.field"
        :label="f.label"
        :testid="`${prefix}-field-${f.field}`"
      >
        <div class="flex min-w-0 items-start gap-1.5" :data-tone="toneOf(f)">
          <CodiconIcon
            :name="fieldIcon(f.field, f.shape, actionWords, false)"
            :size="13"
            class="mt-0.5 shrink-0"
            :class="TONE_TEXT[toneOf(f)]"
          />
          <div class="flex min-w-0 flex-1 flex-col gap-0.5">
            <ClampedContent :lines="6" :toggle-testid="`${prefix}-field-toggle`">
              <div
                class="flex min-w-0 gap-1"
                :class="f.shape === 'kv' ? 'flex-wrap items-start' : 'flex-col items-start'"
              >
                <template v-for="(v, i) in f.values" :key="i">
                  <ExecValue
                    v-if="v.parts.length"
                    :value="v"
                    :shape="f.shape"
                    :field-id="f.field"
                  />
                </template>
              </div>
            </ClampedContent>
            <p
              v-for="(h, i) in hints(f)"
              :key="i"
              class="flex items-start gap-1 text-kira-sm"
              :class="hintText(h.tone)"
              :data-testid="`${prefix}-field-note`"
              :data-tone="h.tone"
            >
              <CodiconIcon
                :name="TONE_GLYPH[h.tone]"
                :size="12"
                class="mt-0.5 shrink-0"
                :class="hintGlyph(h.tone)"
              />
              <span>{{ h.note }}</span>
            </p>
          </div>
        </div>
      </ApprovalDetailItem>
      <ApprovalDetailItem
        v-if="options.length"
        :label="t('studio.dbMcp.approval.exec.options.label')"
        :testid="`${prefix}-options`"
      >
        <div class="flex min-w-0 flex-col gap-1">
          <div class="flex flex-wrap gap-1">
            <Badge
              v-for="f in options"
              :key="f.field"
              :variant="TONE_BADGE[toneOf(f)]"
              :data-testid="`${prefix}-field-${f.field}`"
              :data-tone="toneOf(f)"
            >
              <CodiconIcon :name="fieldIcon(f.field, f.shape, actionWords, true)" :size="12" />
              {{ f.label }}
            </Badge>
          </div>
          <template v-for="f in options" :key="f.field">
            <p
              v-for="(h, i) in hints(f)"
              :key="i"
              class="flex items-start gap-1 text-kira-sm"
              :class="hintText(h.tone)"
              :data-testid="`${prefix}-field-note`"
              :data-tone="h.tone"
            >
              <CodiconIcon
                :name="TONE_GLYPH[h.tone]"
                :size="12"
                class="mt-0.5 shrink-0"
                :class="hintGlyph(h.tone)"
              />
              <span><span class="text-fg">{{ f.label }}</span> · {{ h.note }}</span>
            </p>
          </template>
        </div>
      </ApprovalDetailItem>
    </ApprovalDetails>
  </div>
</template>
