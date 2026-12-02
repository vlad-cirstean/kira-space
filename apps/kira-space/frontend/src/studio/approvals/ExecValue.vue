<script setup lang="ts">
import type { ExecFieldValue, ExecToken } from '@shared/domain/dbmcp';
import { httpMethodToken } from '@shared/domain/http';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Badge } from '@theme/components/ui/badge';
import { methodTextClass } from '@theme/methodColor';
import { computed } from 'vue';
import ExecTokenText from './ExecTokenText.vue';
import { kindIcon } from './execGlyphs';
import { tokenClass } from './execTokens';

// One value of a field by the shape the backend gave it: mounts and ports with arrows, KEY=VALUE as a pill,
// kubectl kinds as icon badges, short single words as chips. Anything else is the token line.
const props = defineProps<{ value: ExecFieldValue; shape: string; fieldId: string }>();

// Chips that may hold long text wrap inside the card instead of clipping.
const CHIP = 'h-auto min-h-control-sm max-w-full whitespace-normal break-all bg-field';
const LINE = 'min-w-0 break-all font-data text-kira-md';
const NUMBERED = ['pullRequest', 'issue', 'number'];

const text = (tokens: readonly ExecToken[] | undefined): string =>
  (tokens ?? []).map((tk, i) => (i > 0 && !tk.join ? ` ${tk.text}` : tk.text)).join('');

// Parts cut at separator tokens: segs[i] and segs[i + 1] sit around seps[i].
const split = computed(() => {
  const segs: ExecToken[][] = [[]];
  const seps: string[] = [];
  for (const tk of props.value.parts) {
    if (tk.kind === 'sep') {
      seps.push(tk.text);
      segs.push([]);
    } else segs[segs.length - 1]?.push(tk);
  }
  return { segs, seps };
});

const mount = computed(() => {
  const { segs } = split.value;
  if (props.shape !== 'mount' || segs.length < 2) return null;
  const mode = text(segs[2]);
  return { src: segs[0] ?? [], dst: segs[1] ?? [], mode, ro: mode === 'ro' };
});

const port = computed(() => {
  const { segs, seps } = split.value;
  if (props.shape !== 'port') return null;
  const hasProto = seps[seps.length - 1] === '/';
  const addr = hasProto ? segs.slice(0, -1) : segs;
  if (addr.length < 1 || addr.length > 3) return null;
  return {
    ip: addr.length === 3 ? addr[0] : undefined,
    host: addr.length >= 2 ? addr[addr.length - 2] : undefined,
    container: addr[addr.length - 1] ?? [],
    proto: hasProto ? text(segs[segs.length - 1]) : '',
  };
});

const kv = computed(() => {
  const { segs, seps } = split.value;
  if (props.shape !== 'kv' || segs.length !== 2 || seps[0] !== '=') return null;
  return { key: text(segs[0]), val: segs[1] ?? [] };
});

const kinds = computed(() => {
  const { segs, seps } = split.value;
  if (props.shape !== 'kind') return null;
  const slash = seps.indexOf('/');
  return {
    words: (slash < 0 ? segs : segs.slice(0, slash + 1)).map(text),
    name: slash < 0 ? undefined : segs[slash + 1],
  };
});

// A single short word without spaces, not a path, body or command.
const chip = computed(() => {
  const [tk, ...rest] = props.value.parts;
  if (tk === undefined || rest.length > 0) return null;
  if (['path', 'body', 'cmd'].includes(tk.kind) || tk.text.length > 32 || /\s/.test(tk.text)) {
    return null;
  }
  return tk;
});
</script>

<template>
  <span
    v-if="mount"
    class="inline-flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 font-data text-kira-md"
    data-shape="mount"
  >
    <ExecTokenText :tokens="mount.src" class="break-all" />
    <span class="sr-only">:</span>
    <CodiconIcon name="arrow-right" :size="12" class="shrink-0 text-muted-foreground" />
    <ExecTokenText :tokens="mount.dst" class="break-all" />
    <CodiconIcon
      :name="mount.ro ? 'lock' : 'unlock'"
      :size="12"
      class="shrink-0"
      :class="mount.ro ? 'text-ok' : 'text-warn'"
    />
    <template v-if="mount.mode">
      <span class="sr-only">:</span>
      <Badge data>{{ mount.mode }}</Badge>
    </template>
  </span>
  <span
    v-else-if="port"
    class="inline-flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 font-data text-kira-md"
    data-shape="port"
  >
    <template v-if="port.ip">
      <ExecTokenText :tokens="port.ip" />
      <span class="text-muted-foreground">·</span>
    </template>
    <template v-if="port.host">
      <ExecTokenText :tokens="port.host" />
      <span class="sr-only">:</span>
      <CodiconIcon name="arrow-right" :size="12" class="shrink-0 text-muted-foreground" />
    </template>
    <ExecTokenText :tokens="port.container" />
    <template v-if="port.proto">
      <span class="sr-only">/</span>
      <Badge data>{{ port.proto }}</Badge>
    </template>
  </span>
  <Badge v-else-if="kv" variant="chip" data :class="CHIP" data-shape="kv">
    <span class="text-syntax-property">{{ kv.key }}</span>
    <span class="text-syntax-meta">=</span>
    <ExecTokenText :tokens="kv.val" />
  </Badge>
  <span
    v-else-if="kinds"
    class="inline-flex min-w-0 flex-wrap items-center gap-1"
    data-shape="kind"
  >
    <Badge v-for="w in kinds.words" :key="w" variant="chip" data :class="CHIP">
      <CodiconIcon :name="kindIcon(w)" :size="12" class="shrink-0 text-muted-foreground" />
      <span class="text-syntax-keyword">{{ w }}</span>
    </Badge>
    <template v-if="kinds.name">
      <span class="sr-only">/</span>
      <ExecTokenText :tokens="kinds.name" :class="LINE" />
    </template>
  </span>
  <Badge
    v-else-if="chip && fieldId === 'method'"
    variant="chip"
    data
    :class="[CHIP, methodTextClass(httpMethodToken(chip.text))]"
    data-token="method"
    >{{
      chip.text
    }}</Badge
  >
  <span
    v-else-if="chip && NUMBERED.includes(fieldId) && chip.kind === 'number'"
    class="font-data text-kira-md"
    data-token="number"
    ><span class="text-muted-foreground">#</span
    ><span :class="tokenClass(chip)">{{ chip.text }}</span></span
  >
  <Badge
    v-else-if="chip"
    variant="chip"
    data
    :class="[CHIP, tokenClass(chip)]"
    :data-token="chip.kind"
    >{{
      chip.text
    }}</Badge
  >
  <div v-else :class="LINE"><ExecTokenText :tokens="value.parts" /></div>
</template>
