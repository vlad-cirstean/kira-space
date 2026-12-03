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

// The settings dialog frame (DialogFrame + "Settings" header), the nav (`sections`/`activeSection`)
// and the draft/dirty/reset engine, generic over `T`, the app's settings shape (a package cannot
// import `state/settingsDomain.ts`'s `Settings`).
//
// `onDismiss` is a plain `emit('close')` with no discard-confirm guard. The footer stays a
// `#footer` scoped slot the app fills.
//
// Field validity comes up from the panes: the `#pane` slot exposes `registerFieldError`, which each
// pane calls once (its lifetime is the whole dialog's) with a `ComputedRef<string | null>` per
// validated field. `isValid` is every registered error being falsy.
//
// Every pane stays mounted for the dialog's lifetime: `v-show`, not `v-if`, on each pane's root. A
// v-if-gated pane would destroy its computeds and registered field error on tab switch, silently
// re-enabling Save on an invalid draft in a hidden section. `v-show` (with `display: contents` on
// each pane's root, so no flex item is added to `.section-pane`) keeps every pane's script, field
// error and Pinia store/`useQuery` alive.
//
// The patch shape `save` receives: each present section holds only its own changed leaves
// (`SectionPatch`, generalising `SettingsPatch`: every field of `settingsPatchSchema` is
// `<Section>.partial().optional()`).
type SectionPatch = { [K in keyof T]?: Partial<T[K]> };

const props = defineProps<{
  sections: readonly string[];
  /** Display label per section id; the id stays the test hook and deep-link key. */
  sectionLabels: Readonly<Record<string, string>>;
  /** Sections drawn as children: nav button indented. */
  indentedSections?: readonly string[];
  initialSection?: string;
  defaults: T;
  current: T;
  save: (patch: SectionPatch) => Promise<void>;
  /** State kept outside the settings draft (the Prompts section's edits): the one Save runs its
   *  `save` first, then the settings patch. */
  extra?: { isDirty: boolean; isValid: boolean; save: () => Promise<void>; discard: () => void };
}>();

const emit = defineEmits<{ close: [] }>();

// Everything the user touches lives in this draft until Save: the store, and so every other window,
// sees nothing until then. The component is created on open and destroyed on close, the draft's
// whole lifetime. JSON round-trip, not structuredClone(): a Pinia store's leaves are reactive
// proxies, which structuredClone throws on.
const cloneSections = (s: T): T => JSON.parse(JSON.stringify(s));

// Frozen at runtime (mutation would be a bug); cast back to plain T so diffSection can compare it
// against the mutable draft without a readonly/mutable type mismatch — mirrors both original files'
// own `as Settings`/`as Pick<Settings, …>` cast at this exact spot.
const baseline = Object.freeze(cloneSections(props.current)) as T;
const draft = reactive(cloneSections(props.current)) as T;

// An array-valued leaf (Kira Space's git.protectedBranches) gets its own array object from
// cloneSections even when unedited, so a bare `!==`/`===` would report it changed/non-default on
// every open; a record leaf (memory.models) likewise. Compared by value instead; every primitive
// leaf still takes the cheap `===` path.
function valuesEqual(a: unknown, b: unknown): boolean {
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => v === b[i]);
  }
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    return JSON.stringify(a) === JSON.stringify(b);
  }
  return a === b;
}

// The generic per-leaf diff Save sends. Walking Object.keys(base) rather than a
// hand-maintained leaf list means a future leaf is picked up with no edit here.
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

// activeSection seeds from the app's own deep-link state (`initialSection`, e.g.
// RequestSettingsPane.vue's "Edit global defaults…" landing on the 'Api' section) — undefined (a plain
// open) falls back to the first section ("Appearance").
const activeSection = ref<string>(props.initialSection ?? props.sections[0]);

// Two generic helpers replace an all-or-nothing Revert to Defaults — a future leaf needs
// no edit here either.
function isAtDefault<S extends keyof T, K extends keyof T[S]>(s: S, k: K): boolean {
  return valuesEqual(draft[s][k], props.defaults[s][k]);
}
function resetLeaf<S extends keyof T, K extends keyof T[S]>(s: S, k: K): void {
  draft[s][k] = props.defaults[s][k];
}

// Field validity, up from the panes (see the file-level comment above for why every pane stays
// mounted for this to be live regardless of the active tab).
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

// Cancel, Escape, the close button and the backdrop all route here —
// the draft dies with the component, no IPC call. Esc, the close button and the backdrop ask
// first while the draft is dirty (DialogContent `dirty`).
function onDismiss(): void {
  emit('close');
}

// Every close route unmounts this component, so one hook discards the extra state for all of them.
onUnmounted(() => props.extra?.discard());

// A failed Save keeps the dialog open and shows the error; only a successful Save closes
// it.
const saving = useAsyncAction(async () => {
  const patch = pendingPatch.value;
  await props.extra?.save();
  if (Object.keys(patch).length > 0) await props.save(patch);
  emit('close');
});
const saveError = saving.error;

// Saving with nothing changed sends no patch at all.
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
