<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import InlineState from '@theme/components/InlineState.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Card } from '@theme/components/ui/card';
import { Popover, PopoverAnchor, PopoverContent } from '@theme/components/ui/popover';
import { Skeleton } from '@theme/components/ui/skeleton';
import { t } from '@theme/i18n';
import { useSpinnerDelay } from '@theme/lib/useSpinnerDelay';
import { cn } from '@theme/lib/utils';
import { useEventListener } from '@vueuse/core';
import QueryState from '@workbench/components/QueryState.vue';
import { RovingFocusGroup, RovingFocusItem } from 'reka-ui';
import { computed, nextTick, ref, useId, useTemplateRef, watch } from 'vue';
import { gapText } from '../artifacts/gapText';
import type { Task } from '../wire';
import AdeLinkAdd from './AdeLinkAdd.vue';
import AdeLinkCard from './AdeLinkCard.vue';
import AdeLinkRow from './AdeLinkRow.vue';
import { CATEGORY_ICON, CATEGORY_LABEL, type LinkItem, type LinkSection } from './linkGroups';
import { useTaskLinks } from './useTaskLinks';

// The task's links as category sections (Pull requests, Tickets, Branches, Deployments, Docs, Chat, Design,
// Other) flowing through balanced CSS columns. Inside a section the task's own (main) links sit in a bordered
// card; related links follow on open ground, muted. A row click opens the link in the browser. Right-click, Space or Alt+Down
// open its card; the `+` opens the add popover. `edit` changes links (Details), `add` only adds (handoff
// dialogs), `view` is read-only. Rows share one tab stop; arrows move through them in reading order.
const props = withDefaults(
  defineProps<{
    task: Task;
    mode: 'edit' | 'view' | 'add';
    /** Archived Details: the session button hands the id up instead of selecting. */
    archived?: boolean;
    /** Dialogs: caps the sections' height; they scroll inside so the notes keep the room. */
    capped?: boolean;
    /** False while a mounted tab is hidden: the links query pauses and refetches when shown again. */
    active?: boolean;
  }>(),
  { active: true },
);
const emit = defineEmits<{ openSession: [sessionId: string] }>();

const links = useTaskLinks(() => props.task, { enabled: () => props.active });
// Like every loading placeholder, the skeleton waits SPINNER_DELAY: a fast first answer never flashes it.
const showSkeleton = useSpinnerDelay(
  () => links.query.isPending.value || links.query.data.value === undefined,
);
const root = useTemplateRef<HTMLElement>('root');
const adder = useTemplateRef<{ file: (raw: string) => void }>('adder');
const openKey = ref<string | null>(null);
const editingKey = ref<string | null>(null);
const addOpen = ref(false);
const hintId = useId();

const canAdd = () => props.mode !== 'view';
const canEdit = (item: LinkItem) =>
  props.mode === 'edit' && item.origin !== 'detected' && item.origin !== 'found';

function openCard(item: LinkItem): void {
  setOpen(item.key, true);
}

// Opens the link, else its card: nothing is left to do for a link with no target.
function openItem(item: LinkItem): void {
  if (!links.openLink(item)) openCard(item);
}

// No trigger returns focus on close: put it back on the row, unless a pointer outside closed it.
function onCardClose(e: Event, item: LinkItem): void {
  if (e.defaultPrevented) return;
  e.preventDefault();
  root.value?.querySelector<HTMLElement>(`[data-key="${CSS.escape(item.key)}"]`)?.focus();
}

function setOpen(key: string, value: boolean): void {
  if (value) {
    openKey.value = key;
    editingKey.value = null;
  } else if (openKey.value === key) {
    openKey.value = null;
    editingKey.value = null;
  }
}

const rows = (): HTMLElement[] =>
  Array.from(root.value?.querySelectorAll<HTMLElement>('[data-testid="ade-links-row"]') ?? []);

const allItems = (sections: readonly LinkSection[]): LinkItem[] =>
  sections.flatMap((s) => [...s.main, ...s.related]);

const BOX_MAX = 5;

// A category becomes whole boxes of at most BOX_MAX rows, split evenly (10 is 5+5, 7 is 4+3). Each box
// repeats the header and holds its own main card, then its related rows, so no card is ever fragmented.
const boxesOf = (s: LinkSection) => {
  const items = [...s.main, ...s.related];
  const size = Math.ceil(items.length / Math.ceil(items.length / BOX_MAX));
  return Array.from({ length: Math.ceil(items.length / size) }, (_, i) => {
    const chunk = items.slice(i * size, (i + 1) * size);
    return {
      key: `${s.id}:${i}`,
      blocks: [
        { tier: 'main' as const, items: chunk.filter((it) => it.tier === 'main') },
        { tier: 'related' as const, items: chunk.filter((it) => it.tier !== 'main') },
      ].filter((blk) => blk.items.length > 0),
    };
  });
};

const boxesById = computed(() => new Map(links.sections.value.map((s) => [s.id, boxesOf(s)])));

// A removed link leaves a gap: focus moves to the row that takes its place, else the `+`.
let focusAfter: number | null = null;
watch(
  () => links.sections.value,
  async (sections) => {
    const keys = new Set(allItems(sections).map((i) => i.key));
    if (openKey.value !== null && !keys.has(openKey.value)) {
      openKey.value = null;
      editingKey.value = null;
    }
    if (focusAfter === null) return;
    const at = focusAfter;
    focusAfter = null;
    await nextTick();
    const all = rows();
    (
      all[Math.min(at, all.length - 1)] ??
      root.value?.querySelector<HTMLElement>('[data-testid="ade-links-add"]')
    )?.focus();
  },
);

async function removeFocused(item: LinkItem, el: HTMLElement): Promise<void> {
  focusAfter = rows().indexOf(el);
  await links.remove(item);
  if (links.error.value) focusAfter = null;
}

const itemOf = (el: HTMLElement): LinkItem | undefined =>
  allItems(links.sections.value).find((i) => i.key === el.dataset.key);

// One handler for the strip: row keys (open, edit, remove, card) and `+`. Arrows, Home and End are the
// roving group's.
function onKeydown(e: KeyboardEvent): void {
  if (e.isComposing || e.defaultPrevented) return;
  const el = (e.target as HTMLElement).closest<HTMLElement>('[data-testid="ade-links-row"]');
  if (!el) return;
  const item = itemOf(el);
  if (!item) return;
  if (e.key === 'Enter') {
    e.preventDefault();
    openItem(item);
  } else if (e.key === ' ') {
    e.preventDefault();
    openCard(item);
  } else if (e.key === 'F2' && canEdit(item)) {
    e.preventDefault();
    openKey.value = item.key;
    editingKey.value = item.key;
  } else if ((e.key === 'Delete' || e.key === 'Backspace') && canEdit(item)) {
    e.preventDefault();
    void removeFocused(item, el);
  } else if (e.key === 'ArrowDown' && e.altKey) {
    e.preventDefault();
    openCard(item);
  } else if (e.key === '+' && canAdd()) {
    e.preventDefault();
    addOpen.value = true;
  }
}

useEventListener(root, 'paste', (e: ClipboardEvent) => {
  const text = e.clipboardData?.getData('text') ?? '';
  const onRow = (e.target as HTMLElement).closest('[data-testid="ade-links-row"]') !== null;
  if (!canAdd() || !onRow || text.trim() === '') return;
  e.preventDefault();
  adder.value?.file(text);
});
</script>

<template>
  <div ref="root" class="flex flex-col gap-0.5" data-testid="ade-links" :data-mode="mode">
    <SectionHeading flush :label="t('space.ade.details.links.title')" data-testid="ade-links-title">
      <AdeLinkAdd v-if="canAdd()" ref="adder" v-model:open="addOpen" :add="links.add">
        <TooltipIconButton
          icon="add"
          :label="t('space.ade.details.addLine.aria')"
          class="shrink-0"
          data-testid="ade-links-add"
        />
      </AdeLinkAdd>
    </SectionHeading>
    <p
      v-if="links.gaps.value.length"
      class="m-0 text-kira-sm text-warn"
      data-testid="ade-links-gaps"
    >
      <span
        v-for="(g, i) in links.gaps.value"
        :key="`${g.source}:${g.repo}`"
        data-testid="ade-links-gap"
        >{{ gapText(g) }}{{ i < links.gaps.value.length - 1 ? ' ' : '' }}</span
      >
    </p>
    <InlineState v-if="links.error.value" kind="error" data-testid="ade-links-error">{{
      links.error.value
    }}</InlineState>
    <span
      v-if="links.sections.value.length"
      :id="hintId"
      class="sr-only"
      data-testid="ade-links-hint"
      >{{
        t('space.ade.links.row.hint')
      }}</span
    >
    <RovingFocusGroup
      loop
      :class="cn('mt-1', capped && 'max-h-72 overflow-y-auto')"
      :data-capped="capped ? 'true' : undefined"
      @keydown="onKeydown"
    >
      <!-- Multi-column flow: headers and rows fill balanced columns, the width sets the count. It sits
           inside the scroller (not on it) so a height cap never turns the overflow into extra columns. -->
      <div class="columns-[200px] gap-x-[28px]" data-testid="ade-links-flow">
        <section
          v-for="s in links.sections.value"
          :key="s.id"
          class="min-w-0"
          data-testid="ade-links-section"
          :data-category="s.id"
        >
          <!-- One edge for header icon, card border and related group; the same border plus padding on
               both groups gives every row the same text indent. Bottom padding (not margin) spaces boxes, 22px,
               so every header sits at the same offset in any column. -->
          <div
            v-for="box in boxesById.get(s.id)"
            :key="box.key"
            class="break-inside-avoid pb-[22px] [-webkit-column-break-inside:avoid]"
            data-testid="ade-links-box"
          >
            <SectionHeading
              flush
              :label="t(CATEGORY_LABEL[s.id])"
              class="mb-1"
              data-testid="ade-links-section-title"
            >
              <template #leading>
                <CodiconIcon :name="CATEGORY_ICON[s.id]" :size="16" class="text-muted-foreground" />
              </template>
            </SectionHeading>
            <component
              :is="block.tier === 'main' ? Card : 'div'"
              v-for="block in box.blocks"
              :key="block.tier"
              :variant="block.tier === 'main' ? 'list' : undefined"
              :class="
                cn(
                  'block min-w-0 border bg-transparent p-1.5',
                  block.tier === 'main' ? 'border-border' : 'border-transparent',
                )
              "
              :data-testid="block.tier === 'main' ? 'ade-links-main' : 'ade-links-related'"
            >
              <Popover
                v-for="item in block.items"
                :key="item.key"
                :open="openKey === item.key"
                @update:open="(v: boolean) => setOpen(item.key, v)"
              >
                <RovingFocusItem as-child>
                  <PopoverAnchor as-child>
                    <AdeLinkRow
                      :item="item"
                      aria-haspopup="dialog"
                      :aria-expanded="openKey === item.key"
                      :aria-describedby="hintId"
                      :data-state="openKey === item.key ? 'open' : 'closed'"
                      @click="openItem(item)"
                      @contextmenu.prevent.stop="openCard(item)"
                    />
                  </PopoverAnchor>
                </RovingFocusItem>
                <PopoverContent
                  align="start"
                  class="w-80"
                  data-testid="ade-links-card"
                  @close-auto-focus="onCardClose($event, item)"
                >
                  <AdeLinkCard
                    :task="task"
                    :item="item"
                    :mode="mode"
                    :archived="archived"
                    :editing="editingKey === item.key"
                    :links="links"
                    @edit="editingKey = item.key"
                    @done="editingKey = null"
                    @open-session="emit('openSession', $event)"
                  />
                </PopoverContent>
              </Popover>
            </component>
          </div>
        </section>
      </div>
    </RovingFocusGroup>
    <QueryState :query="links.query" variant="inline">
      <template #loading>
        <div
          v-if="showSkeleton"
          class="flex min-h-6 items-center gap-1"
          data-testid="ade-links-loading"
        >
          <Skeleton class="h-4 w-1/3" data-testid="ade-links-skeleton" />
        </div>
      </template>
      <InlineState
        v-if="links.sections.value.length === 0"
        kind="empty"
        data-testid="ade-links-empty"
      >
        {{ t('space.ade.details.empty.body')
        }}<template v-if="canAdd()"> {{ t('space.ade.links.empty.hint') }}</template>
      </InlineState>
    </QueryState>
  </div>
</template>
