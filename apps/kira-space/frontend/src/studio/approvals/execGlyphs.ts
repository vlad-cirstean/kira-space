import type { StatusTone } from '@theme/lib/statusTone';

// Codicon names of the exec card. Go owns the structure (group, shape, tone); the glyphs live here, so a new
// field id still renders: it falls back by shape, then to the generic field glyph.

export type ExecEffect = 'read' | 'write' | 'destructive';

/** Tone of the action icon by what the command does. */
export const EFFECT_TONE: Record<ExecEffect, StatusTone> = {
  read: 'ok',
  write: 'warn',
  destructive: 'error',
};

const EFFECT_ICON: Record<ExecEffect, string> = {
  read: 'eye',
  write: 'edit',
  destructive: 'trash',
};

const FIELD_ICON: Readonly<Record<string, string>> = {
  // kubectl
  namespace: 'symbol-namespace',
  allNamespaces: 'symbol-namespace',
  selector: 'filter',
  filter: 'filter',
  pod: 'vm',
  container: 'vm',
  containers: 'vm',
  replicas: 'layers',
  toRevision: 'history',
  file: 'file-code',
  dockerfile: 'file-code',
  kustomization: 'folder',
  buildContext: 'folder',
  directory: 'folder',
  kind: 'symbol-class',
  resource: 'symbol-class',
  // docker
  image: 'package',
  newTag: 'tag',
  tags: 'tag',
  tag: 'tag',
  ports: 'plug',
  env: 'symbol-variable',
  buildArg: 'symbol-variable',
  mounts: 'file-symlink-directory',
  network: 'broadcast',
  workdir: 'folder-opened',
  user: 'person',
  platform: 'device-desktop',
  buildTarget: 'symbol-constant',
  // gh
  pullRequest: 'git-pull-request',
  issue: 'issues',
  run: 'play-circle',
  job: 'play-circle',
  workflow: 'github-action',
  endpoint: 'globe',
  host: 'globe',
  method: 'arrow-swap',
  base: 'git-branch',
  head: 'git-branch',
  ref: 'git-branch',
  branch: 'git-branch',
  newBranch: 'git-branch',
  refspec: 'git-branch',
  labels: 'tag',
  addLabel: 'tag',
  removeLabel: 'tag',
  reviewers: 'person-add',
  addReviewer: 'person-add',
  review: 'comment-discussion',
  comments: 'comment-discussion',
  mergeMethod: 'git-merge',
  author: 'person',
  assignee: 'person',
  title: 'note',
  body: 'comment',
  message: 'comment',
  fields: 'symbol-key',
  json: 'json',
  state: 'pulse',
  status: 'pulse',
  // git
  revision: 'git-commit',
  startPoint: 'git-commit',
  remote: 'cloud',
  stash: 'git-stash',
  path: 'file',
  paths: 'file',
  source: 'file',
  destination: 'file',
  pattern: 'search',
  grep: 'search',
  // output and limits
  output: 'output',
  format: 'output',
  since: 'history',
  tail: 'list-flat',
  last: 'list-flat',
  limit: 'list-flat',
  maxCount: 'list-flat',
  contextLines: 'list-flat',
  lines: 'symbol-ruler',
  maxFilesize: 'symbol-ruler',
  maxTime: 'clock',
  command: 'terminal',
  writesTo: 'save',
  appendsTo: 'save',
  // toggles
  force: 'zap',
  forceDelete: 'zap',
  delete: 'trash',
  deleteBranch: 'trash',
  removeVolumes: 'trash',
  autoRemove: 'trash',
  dryRun: 'shield',
  detach: 'debug-disconnect',
  autoMerge: 'git-merge',
  skipPrompt: 'debug-step-over',
  paginate: 'list-flat',
  followRedirects: 'arrow-right',
  noCache: 'refresh',
  all: 'check-all',
  draft: 'edit',
};

// Fields whose value names itself (a command, a method chip, a URL): no visible caption, the icon's tooltip
// names the field. Every other valued field shows its caption, since its value alone is ambiguous
// (`default`, `3`, `app=web`).
const SELF_EVIDENT = ['command', 'method', 'endpoint', 'args', 'image', 'url'];
const SELF_EVIDENT_SHAPES = ['port', 'mount', 'kv', 'kind', 'body'];

/** Whether a valued field shows its caption beside the icon. */
export const captioned = (id: string, shape: string): boolean =>
  !SELF_EVIDENT.includes(id) && !SELF_EVIDENT_SHAPES.includes(shape);

const SHAPE_ICON: Readonly<Record<string, string>> = {
  path: 'file',
  kv: 'symbol-key',
  mount: 'file-symlink-directory',
  port: 'plug',
  kind: 'symbol-class',
  body: 'note',
};

/** Icon of a field: by id, then by shape, then `check` for a boolean that is on, else the generic field glyph. */
export function fieldIcon(
  id: string,
  shape: string,
  action: readonly string[],
  isBool: boolean,
): string {
  if (id === 'number') return action[0] === 'pr' ? 'git-pull-request' : 'issues';
  return FIELD_ICON[id] ?? SHAPE_ICON[shape] ?? (isBool ? 'check' : 'symbol-field');
}

const ACTION_ICON: Readonly<Record<string, string>> = {
  get: 'eye',
  view: 'eye',
  describe: 'eye',
  inspect: 'eye',
  ls: 'eye',
  list: 'eye',
  show: 'eye',
  status: 'eye',
  top: 'eye',
  checks: 'eye',
  history: 'eye',
  logs: 'output',
  log: 'output',
  diff: 'git-compare',
  delete: 'trash',
  rm: 'trash',
  rmi: 'trash',
  remove: 'trash',
  prune: 'trash',
  clean: 'trash',
  scale: 'arrow-both',
  apply: 'edit',
  create: 'edit',
  edit: 'edit',
  add: 'edit',
  run: 'play',
  exec: 'play',
  start: 'play',
  stop: 'debug-stop',
  kill: 'debug-stop',
  cancel: 'debug-stop',
  restart: 'debug-restart',
  rerun: 'debug-restart',
  undo: 'discard',
  revert: 'discard',
  restore: 'discard',
  pause: 'debug-pause',
  resume: 'debug-continue',
  merge: 'git-merge',
  'cherry-pick': 'git-merge',
  pull: 'cloud-download',
  push: 'cloud-upload',
  fetch: 'sync',
  build: 'tools',
  tag: 'tag',
  commit: 'git-commit',
  switch: 'git-branch',
  checkout: 'git-branch',
  branch: 'git-branch',
  comment: 'comment',
  review: 'comment',
  close: 'circle-slash',
  reopen: 'issue-reopened',
  ready: 'check',
  api: 'globe',
  stash: 'git-stash',
  mv: 'arrow-right',
  grep: 'search',
  blame: 'search',
};

/** Icon of the action: its last verb word, else the effect's icon. */
export function actionIcon(words: readonly string[], effect: ExecEffect): string {
  return ACTION_ICON[words[words.length - 1] ?? ''] ?? EFFECT_ICON[effect];
}

const KIND_ICON: Readonly<Record<string, string>> = {
  pod: 'vm',
  po: 'vm',
  deployment: 'layers',
  deploy: 'layers',
  replicaset: 'layers',
  rs: 'layers',
  statefulset: 'database',
  sts: 'database',
  daemonset: 'server',
  ds: 'server',
  service: 'plug',
  svc: 'plug',
  ingress: 'globe',
  ing: 'globe',
  namespace: 'symbol-namespace',
  ns: 'symbol-namespace',
  configmap: 'settings',
  cm: 'settings',
  secret: 'key',
  job: 'run-all',
  cronjob: 'clock',
  cj: 'clock',
  node: 'server',
  no: 'server',
  persistentvolumeclaim: 'archive',
  pvc: 'archive',
  persistentvolume: 'archive',
  pv: 'archive',
  event: 'bell',
  ev: 'bell',
};

/** Icon of a kubectl kind word: lowercase, singular or plural or short; `kind.group` maps by its first segment. */
export function kindIcon(word: string): string {
  const w = (word.toLowerCase().split('.')[0] ?? '').trim();
  const singular = w.endsWith('ies') ? `${w.slice(0, -3)}y` : w.replace(/s$/, '');
  return KIND_ICON[w] ?? KIND_ICON[singular] ?? 'symbol-class';
}
