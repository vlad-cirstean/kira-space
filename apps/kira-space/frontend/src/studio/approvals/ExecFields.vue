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

// What a command does, as a card: a headline (action icon and verb, then what it acts on), then the other
// fields in the order the backend sent them, never sorted: a labelled row per field with a value and one pill
// block per run of flags that are on in one band. A note sits beside what it explains, once.
const props = defineProps<{ fields: readonly ExecField[]; prefix: string; effect: ExecEffect }>();

type Block =
  | { kind: 'row'; field: ExecField }
  | { kind: 'pills'; group: ExecField['group']; fields: ExecField[] };

const hasParts = (f: ExecField): boolean => f.values.some((v) => v.parts.length > 0);
const action = computed(() => props.fields.find((f) => f.group === 'action'));
const actionWords = computed(() => action.value?.values[0]?.parts.map((p) => p.text) ?? []);
const subjects = computed(() => props.fields.filter((f) => f.group === 'subject'));
const hasHeadline = computed(() => action.value !== undefined || subjects.value.length > 0);
// One pass over the wire order: consecutive valueless fields of one group join one pill block.
const blocks = computed(() => {
  const out: Block[] = [];
  for (const f of props.fields) {
    if (f.group === 'action' || f.group === 'subject') continue;
    const last = out[out.length - 1];
    if (hasParts(f)) out.push({ kind: 'row', field: f });
    else if (last?.kind === 'pills' && last.group === f.group) last.fields.push(f);
    else out.push({ kind: 'pills', group: f.group, fields: [f] });
  }
  return out;
});

const pillLabel = (group: ExecField['group']): string => {
  switch (group) {
    case 'target':
      return t('common.field.scope.label');
    case 'effect':
      return t('studio.settings.exec.rule.effects.label');
    case 'environment':
      return t('studio.dbMcp.approval.exec.runtime.label');
    case 'storage':
      return t('studio.dbMcp.approval.exec.storage.label');
    case 'output':
      return t('studio.dbMcp.approval.exec.display.label');
    default:
      return t('studio.dbMcp.approval.exec.options.label');
  }
};
const pillTestid = (group: string): string =>
  group === 'misc' ? `${props.prefix}-options` : `${props.prefix}-pills-${group}`;

const TONE_RANK: Record<StatusTone, number> = { neutral: 0, info: 0, ok: 1, warn: 2, error: 3 };
// The worst tone of a field's values: it colours the row's icon and a pill.
const toneOf = (f: ExecField): StatusTone =>
  f.values.reduce<StatusTone>(
    (worst, v) => (TONE_RANK[v.tone] > TONE_RANK[worst] ? v.tone : worst),
    'neutral',
  );
// The note of a flag that is on: the backend sends it once per field.
const pillNote = (f: ExecField): string => f.values.find((v) => v.note !== '')?.note ?? '';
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
        :data-field="action.field"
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
        :data-field="f.field"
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
    <ApprovalDetails v-if="blocks.length">
      <template v-for="b in blocks" :key="b.kind === 'row' ? b.field.field : b.fields[0]?.field">
        <ApprovalDetailItem
          v-if="b.kind === 'row'"
          :label="b.field.label"
          :testid="`${prefix}-field-${b.field.field}`"
        >
          <div
            class="flex min-w-0 items-start gap-1.5"
            :data-field="b.field.field"
            :data-tone="toneOf(b.field)"
          >
            <CodiconIcon
              :name="fieldIcon(b.field.field, b.field.shape, actionWords, false)"
              :size="13"
              class="mt-0.5 shrink-0"
              :class="TONE_TEXT[toneOf(b.field)]"
            />
            <ClampedContent
              :lines="6"
              :toggle-testid="`${prefix}-field-toggle`"
              class="min-w-0 flex-1"
            >
              <div
                class="flex min-w-0 gap-1"
                :class="b.field.shape === 'kv' ? 'flex-wrap items-start' : 'flex-col items-start'"
              >
                <template v-for="(v, i) in b.field.values" :key="i">
                  <template v-if="v.parts.length">
                    <ExecValue :value="v" :shape="b.field.shape" :field-id="b.field.field" />
                    <p
                      v-if="v.note && b.field.shape !== 'kv'"
                      class="flex items-start gap-1 text-kira-sm"
                      :class="hintText(v.tone)"
                      :data-testid="`${prefix}-field-note`"
                      :data-tone="v.tone"
                    >
                      <CodiconIcon
                        :name="TONE_GLYPH[v.tone]"
                        :size="12"
                        class="mt-0.5 shrink-0"
                        :class="hintGlyph(v.tone)"
                      />
                      <span>{{ v.note }}</span>
                    </p>
                  </template>
                </template>
                <template v-if="b.field.shape === 'kv'">
                  <p
                    v-for="(v, i) in b.field.values.filter((x) => x.note !== '')"
                    :key="i"
                    class="flex basis-full items-start gap-1 text-kira-sm"
                    :class="hintText(v.tone)"
                    :data-testid="`${prefix}-field-note`"
                    :data-tone="v.tone"
                  >
                    <CodiconIcon
                      :name="TONE_GLYPH[v.tone]"
                      :size="12"
                      class="mt-0.5 shrink-0"
                      :class="hintGlyph(v.tone)"
                    />
                    <span>{{ v.note }}</span>
                  </p>
                </template>
              </div>
            </ClampedContent>
          </div>
        </ApprovalDetailItem>
        <ApprovalDetailItem v-else :label="pillLabel(b.group)" :testid="pillTestid(b.group)">
          <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1">
            <span
              v-for="f in b.fields"
              :key="f.field"
              class="inline-flex items-baseline gap-x-2"
              :class="pillNote(f) ? 'basis-full flex-wrap' : ''"
              :data-field="f.field"
            >
              <Badge
                :variant="TONE_BADGE[toneOf(f)]"
                :data-testid="`${prefix}-field-${f.field}`"
                :data-tone="toneOf(f)"
              >
                <CodiconIcon :name="fieldIcon(f.field, f.shape, actionWords, true)" :size="12" />
                {{ f.label }}
              </Badge>
              <span
                v-if="pillNote(f)"
                class="text-kira-sm"
                :class="hintText(toneOf(f))"
                :data-testid="`${prefix}-field-note`"
                :data-tone="toneOf(f)"
                >{{
                  pillNote(f)
                }}</span
              >
            </span>
          </div>
        </ApprovalDetailItem>
      </template>
    </ApprovalDetails>
  </div>
</template>
