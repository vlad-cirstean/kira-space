<script setup lang="ts">
import { useMutation } from '@tanstack/vue-query';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import { Field, FieldDescription, FieldGroup, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { joinSentences, t } from '@theme/i18n';
import { formatBytes, formatDuration } from '@workbench/behaviour/format';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed, useId } from 'vue';
import { useSettingsStore } from '../../../state/settings';
import {
  HTTP_VERSIONS,
  MAX_REDIRECTS_RANGE,
  MAX_RESPONSE_MB_RANGE,
  REQUEST_TIMEOUT_MS_RANGE,
} from '../../../state/settingsDomain';
import type { HttpRequestTabRecord } from '../../../state/tabDomain';
import { patchHttpRequestTabState } from '../../api/tabs';
import { control } from '../../bridge/control';

// One row per api settings leaf, in SPEC's own order — a control bound to
// tab.state.settings.<leaf>, an "Inherit" checkbox (checked === the leaf is null), and helper text
// naming the inherited value straight off settingsStore.api. No resolver function shared with Go —
// the rule is one `??` per leaf, and writing it twice as a function would be the drift risk, not
// the fix.
const props = defineProps<{ tab: HttpRequestTabRecord }>();
const settingsStore = useSettingsStore();

function patch(fields: Partial<HttpRequestTabRecord['state']['settings']>): void {
  patchHttpRequestTabState(props.tab.id, { settings: { ...props.tab.state.settings, ...fields } });
}

// The schema persists `int().min(0)`: a fractional or negative value would fail hydrate (resetting
// the whole request) and Go's JSON decode. Empty/NaN keeps the previous value.
function boundedInt(
  e: Event,
  range: { readonly min: number; readonly max: number },
): number | undefined {
  const input = e.target as HTMLInputElement;
  const raw = Number(input.value);
  if (input.value.trim() === '' || !Number.isFinite(raw)) return undefined;
  const value = Math.min(range.max, Math.max(range.min, Math.trunc(raw)));
  input.value = String(value);
  return value;
}

const settings = computed(() => props.tab.state.settings);
const global = computed(() => settingsStore.api);

function onHttpVersionChange(value: unknown): void {
  patch({ httpVersion: String(value) as (typeof HTTP_VERSIONS)[number] });
}
function onHttpVersionInherit(inherit: boolean): void {
  patch({ httpVersion: inherit ? null : global.value.httpVersion });
}

function onRequestTimeoutMsInput(e: Event): void {
  const value = boundedInt(e, REQUEST_TIMEOUT_MS_RANGE);
  if (value !== undefined) patch({ requestTimeoutMs: value });
}
function onRequestTimeoutMsInherit(inherit: boolean): void {
  patch({ requestTimeoutMs: inherit ? null : global.value.requestTimeoutMs });
}

function onMaxResponseMbInput(e: Event): void {
  const value = boundedInt(e, MAX_RESPONSE_MB_RANGE);
  if (value !== undefined) patch({ maxResponseMb: value });
}
function onMaxResponseMbInherit(inherit: boolean): void {
  patch({ maxResponseMb: inherit ? null : global.value.maxResponseMb });
}

function onSslVerifyChange(checked: boolean): void {
  patch({ sslVerify: checked });
}
function onSslVerifyInherit(inherit: boolean): void {
  patch({ sslVerify: inherit ? null : global.value.sslVerify });
}

function onFollowRedirectsChange(checked: boolean): void {
  patch({ followRedirects: checked });
}
function onFollowRedirectsInherit(inherit: boolean): void {
  patch({ followRedirects: inherit ? null : global.value.followRedirects });
}

function onMaxRedirectsInput(e: Event): void {
  const value = boundedInt(e, MAX_REDIRECTS_RANGE);
  if (value !== undefined) patch({ maxRedirects: value });
}
function onMaxRedirectsInherit(inherit: boolean): void {
  patch({ maxRedirects: inherit ? null : global.value.maxRedirects });
}

function onDisableCookieJarChange(checked: boolean): void {
  patch({ disableCookieJar: checked });
}
function onDisableCookieJarInherit(inherit: boolean): void {
  patch({ disableCookieJar: inherit ? null : global.value.disableCookieJar });
}

const effectiveFollowRedirects = computed(
  () => settings.value.followRedirects ?? global.value.followRedirects,
);

const confirmDialogStore = useConfirmDialogStore();
const clearJarMutation = useMutation({ mutationFn: () => control.httpClearCookies() });

async function onClearJar(): Promise<void> {
  // The jar is process-wide: this empties every host, not just this request's.
  if (
    !(await confirmDialogStore.confirm({
      title: t('studio.http.settings.clearJar.confirm.title'),
      message: joinSentences(
        t('studio.http.settings.clearJar.confirm.body'),
        t('common.confirm.irreversible.body'),
      ),
      confirmLabel: t('common.action.clear.label'),
      tone: 'danger',
    }))
  )
    return;
  clearJarMutation.reset();
  await clearJarMutation.mutateAsync().catch(() => {
    // shown through clearJarMutation.error
  });
}

function onEditGlobalDefaults(): void {
  useSettingsStore().openSettingsAt('Api');
}

// P110 I2-26: `for`/`id` preserves the old label-wraps-control implicit association (see
// FontSizeField.vue's own precedent comment) now that the field wrapper is a plain <Field> div.
const HTTP_VERSION_ITEMS = computed(() =>
  HTTP_VERSIONS.map((v) => ({
    value: v,
    label: t('studio.http.settings.versionOption.option', { version: v }),
    testid: `http-settings-httpVersion-${v}`,
    disabled: settings.value.httpVersion === null,
  })),
);
const requestTimeoutMsId = useId();
const maxResponseMbId = useId();
const sslVerifyId = useId();
const followRedirectsId = useId();
const maxRedirectsId = useId();
const disableCookieJarId = useId();
const httpVersionInheritId = useId();
const requestTimeoutMsInheritId = useId();
const maxResponseMbInheritId = useId();
const sslVerifyInheritId = useId();
const followRedirectsInheritId = useId();
const maxRedirectsInheritId = useId();
const disableCookieJarInheritId = useId();
</script>

<template>
  <div
    class="flex flex-1 min-h-0 flex-col gap-1.5 overflow-auto p-1.5"
    data-testid="http-settings-pane"
  >
    <Field>
      <div class="flex items-center justify-between gap-1">
        <FieldLabel>{{ t('studio.http.settings.version.label') }}</FieldLabel>
        <Field orientation="horizontal" class="w-auto">
          <Checkbox
            :id="httpVersionInheritId"
            :model-value="settings.httpVersion === null"
            data-testid="http-settings-httpVersion-inherit"
            @update:model-value="(v) => onHttpVersionInherit(v === true)"
          />
          <FieldLabel :for="httpVersionInheritId">{{
            t('common.state.inherit.option')
          }}</FieldLabel>
        </Field>
      </div>
      <SecondaryTabs
        variant="choice"
        size="kira-lg"
        :aria-label="t('studio.http.settings.version.label')"
        data-testid="http-settings-httpVersion"
        :model-value="settings.httpVersion ?? global.httpVersion"
        :items="HTTP_VERSION_ITEMS"
        @update:model-value="onHttpVersionChange"
      />
      <FieldDescription>{{
        t('studio.http.settings.global.status', {
          value: t('studio.http.settings.versionOption.option', { version: global.httpVersion }),
        })
      }}</FieldDescription>
    </Field>

    <Field>
      <div class="flex items-center justify-between gap-1">
        <FieldLabel :for="requestTimeoutMsId">{{
          t('studio.http.settings.timeout.label')
        }}</FieldLabel>
        <Field orientation="horizontal" class="w-auto">
          <Checkbox
            :id="requestTimeoutMsInheritId"
            :model-value="settings.requestTimeoutMs === null"
            data-testid="http-settings-requestTimeoutMs-inherit"
            @update:model-value="(v) => onRequestTimeoutMsInherit(v === true)"
          />
          <FieldLabel :for="requestTimeoutMsInheritId">{{
            t('common.state.inherit.option')
          }}</FieldLabel>
        </Field>
      </div>
      <Input
        :id="requestTimeoutMsId"
        type="number"
        :min="REQUEST_TIMEOUT_MS_RANGE.min"
        :max="REQUEST_TIMEOUT_MS_RANGE.max"
        :disabled="settings.requestTimeoutMs === null"
        data-testid="http-settings-requestTimeoutMs"
        :model-value="String(settings.requestTimeoutMs ?? global.requestTimeoutMs)"
        @input="onRequestTimeoutMsInput"
      />
      <FieldDescription>
        {{
          global.requestTimeoutMs === 0
            ? t('studio.http.settings.globalNoTimeout.status')
            : t('studio.http.settings.global.status', {
                value: formatDuration(global.requestTimeoutMs),
              })
        }}
      </FieldDescription>
    </Field>

    <Field>
      <div class="flex items-center justify-between gap-1">
        <FieldLabel :for="maxResponseMbId">{{
          t('studio.http.settings.maxResponse.label')
        }}</FieldLabel>
        <Field orientation="horizontal" class="w-auto">
          <Checkbox
            :id="maxResponseMbInheritId"
            :model-value="settings.maxResponseMb === null"
            data-testid="http-settings-maxResponseMb-inherit"
            @update:model-value="(v) => onMaxResponseMbInherit(v === true)"
          />
          <FieldLabel :for="maxResponseMbInheritId">{{
            t('common.state.inherit.option')
          }}</FieldLabel>
        </Field>
      </div>
      <Input
        :id="maxResponseMbId"
        type="number"
        :min="MAX_RESPONSE_MB_RANGE.min"
        :max="MAX_RESPONSE_MB_RANGE.max"
        :disabled="settings.maxResponseMb === null"
        data-testid="http-settings-maxResponseMb"
        :model-value="String(settings.maxResponseMb ?? global.maxResponseMb)"
        @input="onMaxResponseMbInput"
      />
      <FieldDescription>
        {{
          global.maxResponseMb === 0
            ? t('studio.http.settings.globalUnlimited.status')
            : t('studio.http.settings.global.status', {
                value: formatBytes(global.maxResponseMb * 1024 * 1024),
              })
        }}
      </FieldDescription>
    </Field>

    <FieldGroup class="items-center">
      <Field orientation="horizontal">
        <Checkbox
          :id="sslVerifyId"
          :model-value="settings.sslVerify ?? global.sslVerify"
          :disabled="settings.sslVerify === null"
          data-testid="http-settings-sslVerify"
          @update:model-value="(v) => onSslVerifyChange(v === true)"
        />
        <FieldLabel :for="sslVerifyId">{{ t('studio.http.settings.verifySsl.label') }}</FieldLabel>
      </Field>
      <Field orientation="horizontal" class="w-auto">
        <Checkbox
          :id="sslVerifyInheritId"
          :model-value="settings.sslVerify === null"
          data-testid="http-settings-sslVerify-inherit"
          @update:model-value="(v) => onSslVerifyInherit(v === true)"
        />
        <FieldLabel :for="sslVerifyInheritId">{{ t('common.state.inherit.option') }}</FieldLabel>
      </Field>
    </FieldGroup>
    <FieldDescription>{{
      t(
        global.sslVerify
          ? 'studio.http.settings.globalOn.status'
          : 'studio.http.settings.globalOff.status',
      )
    }}</FieldDescription>

    <FieldGroup class="items-center">
      <Field orientation="horizontal">
        <Checkbox
          :id="followRedirectsId"
          :model-value="settings.followRedirects ?? global.followRedirects"
          :disabled="settings.followRedirects === null"
          data-testid="http-settings-followRedirects"
          @update:model-value="(v) => onFollowRedirectsChange(v === true)"
        />
        <FieldLabel :for="followRedirectsId">{{
          t('studio.http.settings.followRedirects.label')
        }}</FieldLabel>
      </Field>
      <Field orientation="horizontal" class="w-auto">
        <Checkbox
          :id="followRedirectsInheritId"
          :model-value="settings.followRedirects === null"
          data-testid="http-settings-followRedirects-inherit"
          @update:model-value="(v) => onFollowRedirectsInherit(v === true)"
        />
        <FieldLabel :for="followRedirectsInheritId">{{
          t('common.state.inherit.option')
        }}</FieldLabel>
      </Field>
    </FieldGroup>
    <FieldDescription>{{
      t(
        global.followRedirects
          ? 'studio.http.settings.globalOn.status'
          : 'studio.http.settings.globalOff.status',
      )
    }}</FieldDescription>

    <Field>
      <div class="flex items-center justify-between gap-1">
        <FieldLabel :for="maxRedirectsId">{{
          t('studio.http.settings.maxRedirects.label')
        }}</FieldLabel>
        <Field orientation="horizontal" class="w-auto">
          <Checkbox
            :id="maxRedirectsInheritId"
            :model-value="settings.maxRedirects === null"
            data-testid="http-settings-maxRedirects-inherit"
            @update:model-value="(v) => onMaxRedirectsInherit(v === true)"
          />
          <FieldLabel :for="maxRedirectsInheritId">{{
            t('common.state.inherit.option')
          }}</FieldLabel>
        </Field>
      </div>
      <Input
        :id="maxRedirectsId"
        type="number"
        :min="MAX_REDIRECTS_RANGE.min"
        :max="MAX_REDIRECTS_RANGE.max"
        :disabled="settings.maxRedirects === null || !effectiveFollowRedirects"
        data-testid="http-settings-maxRedirects"
        :model-value="String(settings.maxRedirects ?? global.maxRedirects)"
        @input="onMaxRedirectsInput"
      />
      <FieldDescription v-if="!effectiveFollowRedirects">
        {{ t('studio.http.settings.redirectsOff.description') }}
      </FieldDescription>
      <FieldDescription v-else>{{
        t('studio.http.settings.global.status', { value: global.maxRedirects })
      }}</FieldDescription>
    </Field>

    <FieldGroup class="items-center">
      <Field orientation="horizontal">
        <Checkbox
          :id="disableCookieJarId"
          :model-value="settings.disableCookieJar ?? global.disableCookieJar"
          :disabled="settings.disableCookieJar === null"
          data-testid="http-settings-disableCookieJar"
          @update:model-value="(v) => onDisableCookieJarChange(v === true)"
        />
        <FieldLabel :for="disableCookieJarId">{{
          t('studio.http.settings.disableJar.label')
        }}</FieldLabel>
      </Field>
      <Field orientation="horizontal" class="w-auto">
        <Checkbox
          :id="disableCookieJarInheritId"
          :model-value="settings.disableCookieJar === null"
          data-testid="http-settings-disableCookieJar-inherit"
          @update:model-value="(v) => onDisableCookieJarInherit(v === true)"
        />
        <FieldLabel :for="disableCookieJarInheritId">{{
          t('common.state.inherit.option')
        }}</FieldLabel>
      </Field>
    </FieldGroup>
    <FieldDescription>{{
      t(
        global.disableCookieJar
          ? 'studio.http.settings.globalOff.status'
          : 'studio.http.settings.globalOn.status',
      )
    }}</FieldDescription>

    <Button
      variant="toolbar"
      size="kira"
      class="self-start"
      :pending="clearJarMutation.isPending.value"
      data-testid="http-settings-clear-jar"
      @click="onClearJar"
    >
      <CodiconIcon name="clear-all" :size="13" />{{ t('studio.http.settings.clearJar.label') }}
    </Button>
    <Alert
      v-if="clearJarMutation.error.value"
      strip
      variant="error"
      data-testid="http-settings-clear-jar-error"
    >
      <AlertDescription>{{ clearJarMutation.error.value.message }}</AlertDescription>
    </Alert>
    <FieldDescription>{{ t('studio.http.settings.clearJar.description') }}</FieldDescription>

    <Button
      variant="link"
      size="inline"
      class="self-start"
      data-testid="http-settings-edit-global"
      @click="onEditGlobalDefaults"
    >
      {{ t('studio.http.settings.editGlobal.label') }}
    </Button>
  </div>
</template>
