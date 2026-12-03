<script setup lang="ts">
import { Badge } from '@theme/components/ui/badge';
import { FieldDescription } from '@theme/components/ui/field';
import { Separator } from '@theme/components/ui/separator';
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@theme/components/ui/tooltip';
// Tooltip for SlickGrid header cells (grid-built DOM, no `TooltipTrigger`): a header-row
// `pointermove` resolves `[data-kira-tip]` and drives TooltipAnchorBridge.
import { useEventListener } from '@vueuse/core';
import { computed, ref } from 'vue';
import TooltipAnchorBridge from './TooltipAnchorBridge.vue';

/** Structured half of a tooltip in `data-kira-tip-parts`, so `data-kira-tip` stays plain text (a11y
 * mirror, Playwright). */
interface TooltipContentShape {
  title: string;
  meta?: string;
  metaColor?: string;
  tags?: string[];
  body?: string;
  /** A labelled block below a separator; label already translated. */
  note?: { label: string; text: string };
}

const TIP_ATTR = 'data-kira-tip';
const PARTS_ATTR = 'data-kira-tip-parts';

const props = defineProps<{
  /** Header row element(s), not `document`: no cross-talk between grids; an array, as SlickGrid
   * splits the header in two panes. */
  container: HTMLElement[] | HTMLElement | null;
}>();

const bridge = ref<InstanceType<typeof TooltipAnchorBridge> | null>(null);
const hoveredEl = ref<HTMLElement | null>(null);

function readParts(el: HTMLElement): TooltipContentShape | null {
  const raw = el.getAttribute(PARTS_ATTR);
  if (!raw) return null;
  try {
    return JSON.parse(raw) as TooltipContentShape;
  } catch {
    return null;
  }
}

const plainText = computed(() => hoveredEl.value?.getAttribute(TIP_ATTR) ?? '');
const parts = computed(() => (hoveredEl.value ? readParts(hoveredEl.value) : null));

function leave(): void {
  if (!hoveredEl.value) return;
  hoveredEl.value.removeAttribute('aria-describedby');
  bridge.value?.onTriggerLeave();
  hoveredEl.value = null;
  bridge.value?.onTriggerChange(undefined);
}

function enter(el: HTMLElement): void {
  if (el === hoveredEl.value) return;
  leave();
  hoveredEl.value = el;
  bridge.value?.onTriggerChange(el);
  bridge.value?.onTriggerEnter();
  const id = bridge.value?.contentId;
  if (id) el.setAttribute('aria-describedby', id);
}

function onPointerMove(e: PointerEvent): void {
  const el = (e.target as HTMLElement | null)?.closest<HTMLElement>(`[${TIP_ATTR}]`) ?? null;
  if (el) enter(el);
  else leave();
}

// A focusable row/checkbox behind `data-kira-tip` opens its tip on keyboard focus, like reka's
// TooltipTrigger.
function onFocusIn(e: FocusEvent): void {
  const el = (e.target as HTMLElement | null)?.closest<HTMLElement>(`[${TIP_ATTR}]`) ?? null;
  if (!el) return;
  enter(el);
  bridge.value?.onOpen();
}

function onFocusOut(e: FocusEvent): void {
  const related = e.relatedTarget as Node | null;
  if (hoveredEl.value && (!related || !hoveredEl.value.contains(related))) leave();
}

const containerRef = computed(() => props.container);
useEventListener(containerRef, 'pointermove', onPointerMove, { passive: true });
useEventListener(containerRef, 'pointerleave', leave);
useEventListener(containerRef, 'focusin', onFocusIn);
useEventListener(containerRef, 'focusout', onFocusOut);
</script>

<template>
  <TooltipProvider>
    <Tooltip>
      <!-- PopperAnchor is not public; this inert 0x0 span donates TooltipTrigger's `reference`. -->
      <TooltipTrigger as-child :reference="hoveredEl ?? undefined">
        <span aria-hidden="true" class="pointer-events-none fixed size-0" />
      </TooltipTrigger>
      <TooltipAnchorBridge ref="bridge" />
      <TooltipContent>
        <div v-if="parts" class="flex flex-col items-stretch gap-1.5 py-1">
          <div class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5" data-testid="tooltip-header">
            <span class="font-data font-medium wrap-anywhere" data-testid="tooltip-title">{{
              parts.title
            }}</span>
            <span
              v-if="parts.meta"
              class="font-data text-kira-sm"
              data-testid="tooltip-meta"
              :style="parts.metaColor ? { color: parts.metaColor } : undefined"
              >{{
                parts.meta
              }}</span
            >
          </div>
          <div v-if="parts.tags?.length" class="flex flex-wrap gap-1" data-testid="tooltip-tags">
            <Badge
              v-for="tag in parts.tags"
              :key="tag"
              variant="chip"
              data
              class="h-auto border border-border text-kira-sm"
              data-testid="tooltip-tag"
              >{{
                tag
              }}</Badge
            >
          </div>
          <FieldDescription v-if="parts.body" data-testid="tooltip-body">{{
            parts.body
          }}</FieldDescription>
          <template v-if="parts.note">
            <Separator />
            <div class="flex flex-col gap-0.5" data-testid="tooltip-note">
              <span
                class="text-kira-sm font-medium text-muted-foreground"
                data-testid="tooltip-note-label"
                >{{
                  parts.note.label
                }}</span
              >
              <p class="text-kira-sm wrap-anywhere" data-testid="tooltip-note-text">{{
                parts.note.text
              }}</p>
            </div>
          </template>
        </div>
        <template v-else>{{ plainText }}</template>
      </TooltipContent>
    </Tooltip>
  </TooltipProvider>
</template>
