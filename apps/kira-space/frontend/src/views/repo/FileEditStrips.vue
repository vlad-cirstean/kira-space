<script setup lang="ts">
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import SaveConflictAlert from '@workbench/config/SaveConflictAlert.vue';
import type { EditConflict } from '../../state/fileEdit';

// The strips every editable file view shows under its toolbar: save conflict, save error and, for
// the always-editable views, the unsaved banner with its Save button.
defineProps<{
  dirty: boolean;
  saving: boolean;
  conflict: EditConflict | null;
  error: string | null;
  banner: boolean;
  testidPrefix: string;
}>();
defineEmits<{ save: []; reload: []; overwrite: [] }>();
</script>

<template>
  <SaveConflictAlert
    v-if="conflict"
    variant="warn"
    strip
    :error="
      conflict === 'gone'
        ? t('space.repo.file.deletedOnDisk.body')
        : t('space.repo.file.changedOnDisk.body')
    "
    conflict
    :testid-prefix="testidPrefix"
    @reload="$emit('reload')"
    @overwrite="$emit('overwrite')"
  />
  <Alert v-if="error" variant="error" strip :data-testid="`${testidPrefix}-edit-error`">
    <AlertDescription>{{ error }}</AlertDescription>
  </Alert>
  <Alert
    v-if="banner && dirty && !conflict"
    variant="info"
    strip
    icon="circle-filled"
    role="status"
    aria-live="polite"
    :data-testid="`${testidPrefix}-unsaved`"
  >
    <AlertDescription>{{ t('common.state.unsavedChanges.status') }}</AlertDescription>
    <AlertAction>
      <Button
        variant="dialog-primary"
        size="kira"
        shortcut="form.save"
        :pending="saving"
        :data-testid="`${testidPrefix}-save`"
        @click="$emit('save')"
      >
        {{ t('common.action.save.label') }}
      </Button>
    </AlertAction>
  </Alert>
</template>
