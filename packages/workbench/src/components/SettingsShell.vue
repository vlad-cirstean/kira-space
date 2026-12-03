<script setup lang="ts" generic="T extends Record<string, Record<string, unknown>>">
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter as UiDialogFooter,
} from '@theme/components/ui/dialog';
import { t } from '@theme/i18n';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import type { ComputedRef, Ref } from 'vue';
import { computed, onUnmounted, reactive, ref } from 'vue';
import { useAsyncAction } from '../behaviour/asyncAction';

// Panes stay mounted (`v-show`): a `v-if` pane would drop its field error and re-enable Save on an
// invalid draft.
type SectionPatch = { [K in keyof T]?: Partial<T[K]> };

const props = defineProps<{
  sections: readonly string[];
  sectionLabels: Readonly<Record<string, string>>;
  /** Sections drawn as children: nav button indented. */
  indentedSections?: readonly string[];
  initialSection?: string;
  defaults: T;
  current: T;
  save: (patch: SectionPatch) => Promise<void>;
  /** Outside the settings draft; its `save` runs before the settings patch. */
  extra?: { isDirty: boolean; isValid: boolean; save: () => Promise<void>; discard: () => void };
}>();

const emit = defineEmits<{ close: [] }>();

// Edits stay in this draft until Save. JSON round-trip, not structuredClone(): it throws on a Pinia
// store's reactive proxies.
const cloneSections = (s: T): T => JSON.parse(JSON.stringify(s));

// Frozen so mutation is a bug; cast back to T to compare against the draft.
const baseline = Object.freeze(cloneSections(props.current)) as T;
const draft = reactive(cloneSections(props.current)) as T;

// Arrays and records get fresh copies from cloneSections, so compare by value; primitives take
// `===`.
function valuesEqual(a: unknown, b: unknown): boolean {
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => v === b[i]);
  }
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    return JSON.stringify(a) === JSON.stringify(b);
  }
  return a === b;
}

// Walks Object.keys(base), so a future leaf needs no edit here.
function diffSection<S extends object>(base: S, current: S): Partial<S> | undefined {
  const changed: Partial<S> = {};
  let anyChanged = false;
  for (const key of Object.keys(base) as (keyof S)[]) {
    if (!valuesEqual(current[key], base[key])) {
      changed[key] = current[key];
      anyChanged = true;
    }
  }
  return anyChanged ? changed : undefined;
}

const pendingPatch = computed<SectionPatch>(() => {
  const patch: SectionPatch = {};
  for (const key of Object.keys(baseline) as (keyof T)[]) {
    const section = diffSection(baseline[key], draft[key]);
    if (section) patch[key] = section;
  }
  return patch;
});

const isDirty = computed(
  () => Object.keys(pendingPatch.value).length > 0 || props.extra?.isDirty === true,
);

// `initialSection` is the deep-link seed; undefined falls back to the first section.
const activeSection = ref<string>(props.initialSection ?? props.sections[0]);

function isAtDefault<S extends keyof T, K extends keyof T[S]>(s: S, k: K): boolean {
  return valuesEqual(draft[s][k], props.defaults[s][k]);
}
function resetLeaf<S extends keyof T, K extends keyof T[S]>(s: S, k: K): void {
  draft[s][k] = props.defaults[s][k];
}

const fieldErrors = reactive(new Map<string, Ref<string | null> | ComputedRef<string | null>>());
function registerFieldError(
  id: string,
  error: Ref<string | null> | ComputedRef<string | null>,
): void {
  fieldErrors.set(id, error);
}
const isValid = computed(() => {
  if (props.extra && !props.extra.isValid) return false;
  for (const error of fieldErrors.values()) {
    if (error.value) return false;
  }
  return true;
});

// Every close route lands here; all but Cancel ask first while dirty (DialogContent `dirty`).
function onDismiss(): void {
  emit('close');
}

// Every close route unmounts, so one hook discards the extra state.
onUnmounted(() => props.extra?.discard());

// A failed Save keeps the dialog open; only success closes it.
const saving = useAsyncAction(async () => {
  const patch = pendingPatch.value;
  await props.extra?.save();
  if (Object.keys(patch).length > 0) await props.save(patch);
  emit('close');
});
const saveError = saving.error;

async function onSave(): Promise<void> {
  if (!isValid.value) return;
  if (Object.keys(pendingPatch.value).length === 0 && !props.extra?.isDirty) {
    saving.reset();
    emit('close');
    return;
  }
  await saving.run();
}
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && onDismiss()">
    <DialogContent size="xl" fixed-height :dirty="isDirty" data-testid="settings-dialog">
      <DialogHeader close-testid="settings-dialog-close">
        <DialogTitle>{{ t('common.module.settings.label') }}</DialogTitle>
      </DialogHeader>

      <DialogBody flush>
        <div class="flex min-h-0 flex-1 flex-row">
          <nav class="w-44 shrink-0 min-h-0 overflow-y-auto flex flex-col gap-px py-1.5 px-1">
            <button
              v-for="section in sections"
              :key="section"
              type="button"
              :class="
                cn(
                  'text-left border-none',
                  rowVariants({ layout: 'nav', selected: activeSection === section }),
                  indentedSections?.includes(section) && 'pl-4',
                )
              "
              :aria-current="activeSection === section ? 'page' : undefined"
              :data-testid="`settings-section-${section}`"
              @click="activeSection = section"
            >
              {{ sectionLabels[section] }}
            </button>
          </nav>

          <section class="flex-1 overflow-auto flex flex-col p-3 gap-3">
            <slot
              name="pane"
              :active-section="activeSection"
              :draft="draft"
              :is-at-default="isAtDefault"
              :reset-leaf="resetLeaf"
              :register-field-error="registerFieldError"
            />
          </section>
        </div>
      </DialogBody>

      <UiDialogFooter>
        <template #start>
          <slot name="footerStart" :is-dirty="isDirty" :save-error="saveError" />
        </template>
        <slot
          name="footer"
          :is-dirty="isDirty"
          :is-valid="isValid"
          :save-error="saveError"
          :on-save="onSave"
          :on-dismiss="onDismiss"
        />
      </UiDialogFooter>
    </DialogContent>
  </Dialog>
</template>
