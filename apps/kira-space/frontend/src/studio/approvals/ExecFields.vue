<script setup lang="ts">
import type { ExecField, ExecFieldValue } from '@shared/domain/dbmcp';
import CodiconIcon from '@theme/CodiconIcon.vue';
import KeyValueList from '@theme/components/KeyValueList.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { type StatusTone, TONE_BADGE, TONE_TEXT } from '@theme/lib/statusTone';
import { computed, ref } from 'vue';
import ExecNote from './ExecNote.vue';
import ExecValue from './ExecValue.vue';
import { actionIcon, EFFECT_TONE, type ExecEffect, fieldIcon } from './execGlyphs';

// What a command does, as a card on one three-column grid (KeyValueList `annotated`): a key column (visible caption
// and icon, right-aligned), a command column every value starts in, and a notes column every note starts in. Lines
// are subgrids, so columns align across fields. A headline (action verb, then what it acts on), then the other
// fields in the order the backend sent them, never sorted: a row per field with a value and one pill block per
// run of flags that are on in one band. A note sits on the line of the flag it explains, once. The default slot
// (the raw command) spans the command and notes columns.
const props = defineProps<{ fields: readonly ExecField[]; prefix: string; effect: ExecEffect }>();

// More values than this fold behind a Show more link.
const FOLD_AFTER = 6;

type PillLine = { fields: ExecField[]; note: string; tone: StatusTone };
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

// Pills with no note pack on one line; a pill with a note takes a line of its own, so its note sits beside it.
// The wire order holds.
const pillLines = (fields: readonly ExecField[]): PillLine[] => {
  const out: PillLine[] = [];
  for (const f of fields) {
    const note = pillNote(f);
    const last = out[out.length - 1];
    if (note === '' && last !== undefined && last.note === '') last.fields.push(f);
    else out.push({ fields: [f], note, tone: toneOf(f) });
  }
  return out;
};

const valueLines = (f: ExecField): ExecFieldValue[] => f.values.filter((v) => v.parts.length > 0);
const expanded = ref<Record<string, boolean>>({});
const shown = (f: ExecField): ExecFieldValue[] => {
  const all = valueLines(f);
  return expanded.value[f.field] || all.length <= FOLD_AFTER ? all : all.slice(0, FOLD_AFTER);
};
const toggleable = (f: ExecField): boolean => valueLines(f).length > FOLD_AFTER;
</script>

<template>
  <div class="@container" :data-testid="`${prefix}-fields`">
    <KeyValueList columns="annotated">
      <span v-if="action" class="col-start-1 w-4" aria-hidden="true" />
      <div
        v-if="hasHeadline"
        class="col-span-2 col-start-2 flex flex-wrap items-baseline gap-x-3 gap-y-1"
        :data-testid="`${prefix}-headline`"
      >
        <span
          v-if="action"
          class="relative inline-flex items-baseline"
          :data-testid="`${prefix}-field-action`"
          :data-field="action.field"
          :data-tone="EFFECT_TONE[effect]"
        >
          <span class="sr-only">{{ action.label }}</span>
          <CodiconIcon
            :name="actionIcon(actionWords, effect)"
            :size="16"
            class="absolute top-1/2 right-full mr-3 -translate-y-1/2"
            :class="TONE_TEXT[EFFECT_TONE[effect]]"
          />
          <span class="font-data text-kira-md font-medium text-fg">{{
            actionWords.join(' ')
          }}</span>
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
      <template v-for="b in blocks" :key="b.kind === 'row' ? b.field.field : b.fields[0]?.field">
        <template v-if="b.kind === 'row'">
          <dt class="col-start-1 flex items-baseline justify-end gap-1.5">
            <span class="text-kira-sm text-muted-foreground" :data-testid="`${prefix}-caption`">{{
              b.field.label
            }}</span>
            <span class="inline-flex w-4 justify-center">
              <CodiconIcon
                :name="fieldIcon(b.field.field, b.field.shape, actionWords, false)"
                :size="13"
                class="relative top-0.5 shrink-0"
                :class="TONE_TEXT[toneOf(b.field)]"
              />
            </span>
          </dt>
          <dd
            class="col-span-2 col-start-2 m-0 grid min-w-0 grid-cols-subgrid gap-y-1"
            :data-testid="`${prefix}-field-${b.field.field}`"
            :data-field="b.field.field"
            :data-tone="toneOf(b.field)"
          >
            <div
              v-for="(v, i) in shown(b.field)"
              :key="i"
              class="col-span-2 grid min-w-0 grid-cols-subgrid items-baseline justify-items-start"
              :data-testid="`${prefix}-line`"
            >
              <ExecValue
                :value="v"
                :shape="b.field.shape"
                :field-id="b.field.field"
                class="max-w-full"
              />
              <ExecNote v-if="v.note" :text="v.note" :tone="v.tone" :prefix="prefix" />
            </div>
            <Button
              v-if="toggleable(b.field)"
              variant="link"
              size="inline"
              class="col-start-1 justify-self-start"
              :aria-expanded="!!expanded[b.field.field]"
              :data-testid="`${prefix}-field-toggle`"
              @click="expanded[b.field.field] = !expanded[b.field.field]"
              >{{
                expanded[b.field.field]
                  ? t('common.action.showLess.label')
                  : t('common.action.showMore.label')
              }}</Button
            >
          </dd>
        </template>
        <template v-else>
          <dt class="col-start-1 flex h-control-sm items-center justify-end gap-1.5 self-start">
            <span class="text-kira-sm text-muted-foreground" :data-testid="`${prefix}-caption`">{{
              pillLabel(b.group)
            }}</span>
            <span class="inline-flex w-4" aria-hidden="true" />
          </dt>
          <dd
            class="col-span-2 col-start-2 m-0 grid min-w-0 grid-cols-subgrid gap-y-1"
            :data-testid="pillTestid(b.group)"
          >
            <div
              v-for="(line, i) in pillLines(b.fields)"
              :key="i"
              class="col-span-2 grid min-w-0 grid-cols-subgrid items-baseline justify-items-start"
              :data-testid="`${prefix}-line`"
            >
              <div class="flex min-w-0 flex-wrap gap-1">
                <span
                  v-for="f in line.fields"
                  :key="f.field"
                  class="inline-flex"
                  :data-field="f.field"
                >
                  <Badge
                    :variant="TONE_BADGE[toneOf(f)]"
                    :data-testid="`${prefix}-field-${f.field}`"
                    :data-tone="toneOf(f)"
                  >
                    <CodiconIcon
                      :name="fieldIcon(f.field, f.shape, actionWords, true)"
                      :size="12"
                    />
                    {{ f.label }}
                  </Badge>
                </span>
              </div>
              <ExecNote v-if="line.note" :text="line.note" :tone="line.tone" :prefix="prefix" />
            </div>
          </dd>
        </template>
      </template>
      <div v-if="$slots.default" class="col-span-2 col-start-2 min-w-0"><slot /></div>
    </KeyValueList>
  </div>
</template>
