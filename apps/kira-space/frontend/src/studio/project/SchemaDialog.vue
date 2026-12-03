<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { FieldDescription, FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { paneFrame } from '@theme/lib/frames';
import { useDebounceFn } from '@vueuse/core';
import { useMutationAction } from '@workbench/behaviour/asyncAction';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import MonacoHost from '../editor/MonacoHost.vue';
import { useConnectionsStore } from '../state/connections';
import {
  ddlParseSummary,
  ensureDdl,
  schemaDialectFor,
  sqlKeywordCompletionSourceFor,
  useSaveDdlMutation,
  useSchemaDialogStore,
} from '../state/schemas';

// The DDL document a user pastes for one connection, staged until Save: the draft is component-local, cloned at open; Escape, the close button and the backdrop discard silently, only Save writes. schemaDialectFor/ddlParseSummary (state/schemas.ts) are the one dispatch into the SQL surface, since project/ may not import views/.
// Schema metadata is served by schema-aware completion (state/schemaColumns.ts), so this document is a deliberate override for what that cache cannot serve: a schema that does not exist yet, an engine without SchemaColumns, or a connection this app cannot introspect.

const DDL_SOURCES = {
  pgDump: 'pg_dump --schema-only',
  showCreate: 'SHOW CREATE TABLE',
  sqliteSchema: '.schema',
};

const connectionsStore = useConnectionsStore();
const schemaDialogStore = useSchemaDialogStore();
const saveAction = useMutationAction(useSaveDdlMutation());
const saving = saveAction.pending;
const saveError = saveAction.error;
const draft = ref('');
const loaded = ref('');
const dirty = computed(() => draft.value !== loaded.value);

// `draft` updates every keystroke, but the parse summary reads this debounced copy: a full Lezer parse (up to ~58ms on a 200-table schema, over the 50ms interaction budget) must not run per keystroke. TIMING.preview, as MonacoHost.vue's marker debounce; an external load writes both refs immediately.
const debouncedDraft = ref('');
const setDebouncedDraft = useDebounceFn((text: string) => {
  debouncedDraft.value = text;
}, TIMING.preview);
onBeforeUnmount(() => setDebouncedDraft.cancel());

const connectionId = computed(() => schemaDialogStore.connectionId);
const connectionKind = computed(() => connectionsStore.connectionRecord(connectionId.value)?.kind);
const connectionName = computed(
  () => connectionsStore.connectionRecord(connectionId.value)?.name ?? '',
);
const dialect = computed(() => schemaDialectFor(connectionKind.value));
// MonacoHost has no implicit language-data keyword source: `:autocomplete="true"` alone offered dialect keyword/type completion before (lang-sql's default); this makes that source explicit.
const completionSources = computed(() => {
  const source = sqlKeywordCompletionSourceFor(connectionKind.value);
  return source && [source];
});

// Reset synchronously before the `await` below and discard the response if the dialog moved to another connection: a slow open of A landing after a fast open of B would put A's DDL in B's draft, and Save would write it to B's connection_ddl row.
watch(
  () => schemaDialogStore.connectionId,
  async (id) => {
    // The dialog unmounts only on close (ProjectPanel.vue's `v-if` gates on `open`, not `connectionId`), so switching connections reuses this instance and a debounce timer from the previous connection's typing would fire later and clobber this debouncedDraft.
    setDebouncedDraft.cancel();
    draft.value = '';
    loaded.value = '';
    debouncedDraft.value = '';
    if (!id) return;
    const ddl = await ensureDdl(id);
    if (schemaDialogStore.connectionId !== id) return; // superseded by a later open
    draft.value = ddl;
    loaded.value = ddl;
    debouncedDraft.value = ddl;
  },
  { immediate: true },
);

// Live parse summary ("N tables, M columns"): the only feedback that DDL is understood. ddl.ts's extractor never throws or reports a parse error (an unrecognised statement is skipped), so recognising nothing is the one failure state shown.
const parseSummary = computed(() => ddlParseSummary(connectionKind.value, debouncedDraft.value));

function onDocChange(text: string): void {
  draft.value = text;
  void setDebouncedDraft(text);
}

async function onSave(): Promise<void> {
  const id = connectionId.value;
  if (!id || saving.value) return;
  // A rejected save shows in the footer strip; the dialog stays open.
  if (await saveAction.run({ connectionId: id, ddl: draft.value })) {
    schemaDialogStore.closeSchemaDialog();
  }
}
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && schemaDialogStore.closeSchemaDialog()">
    <DialogContent size="xl" fixed-height :dirty="dirty" data-testid="schema-dialog">
      <DialogHeader close-testid="schema-dialog-close">
        <DialogTitle>{{
          connectionName
            ? t('studio.project.schemaDialog.dialog.named.title', { connectionName })
            : t('studio.project.schemaDialog.dialog.title')
        }}</DialogTitle>
        <DialogDescription>{{ t('studio.project.schemaDialog.intro.body') }}</DialogDescription>
      </DialogHeader>

      <DialogBody>
        <div :class="[paneFrame, 'flex-1']">
          <!-- `completionSources` (state/schemas.ts sqlKeywordCompletionSourceFor; project/ may not import views/ per biome.json) gives dialect-correct keyword/type completion for hand-typing VARCHAR, NUMERIC(10,2), REFERENCES.
             Relation/column completion from this document's own text is not offered. -->
          <MonacoHost
            :doc="draft"
            language="sql"
            :sql-dialect="dialect"
            :autocomplete="true"
            :completion-sources="completionSources"
            @update:doc="onDocChange"
          />
        </div>
        <Alert variant="info" data-testid="schema-parse-summary">
          <AlertDescription>
            <span v-if="parseSummary">{{ parseSummary }}</span>
            <FieldDescription v-else>
              <CatalogText k="studio.project.schemaDialog.pasteHint.hint">
                <template #pgDump><span class="font-data">{{ DDL_SOURCES.pgDump }}</span></template>
                <template #showCreate
                  ><span class="font-data">{{ DDL_SOURCES.showCreate }}</span></template
                >
                <template #sqliteSchema
                  ><span class="font-data">{{ DDL_SOURCES.sqliteSchema }}</span></template
                >
              </CatalogText>
            </FieldDescription>
          </AlertDescription>
        </Alert>
      </DialogBody>

      <DialogFooter>
        <template #start>
          <FieldError v-if="saveError" data-testid="schema-save-error">{{ saveError }}</FieldError>
          <span v-else
            ><CatalogText k="studio.project.connectionScope.hint">
              <template #connectionName
                ><span class="font-data">{{ connectionName }}</span></template
              >
            </CatalogText></span
          >
        </template>
        <Button variant="dialog-primary" size="kira-lg" :pending="saving" @click="onSave">
          {{ t('common.action.save.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
