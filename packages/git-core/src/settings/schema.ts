/**
 * One settings schema in `core`, before ~15 settings accrete in two places; a host's own settings
 * surface reads the same schema rather than inventing a second one. `SETTINGS` below is that one
 * place.
 *
 * Each later phase adds its own with its own consumer; the schema's value is being the one place,
 * not being complete on day one.
 */
import { assert } from '../lib/assert.ts';
import type { TextRef } from '../lib/textRef.ts';

/** `docs/plans/P7.md` W7/D43: `"stringArray"` is the first array-valued setting type — added for
 *  `kiraSpace.review.baseCandidates` (§6.8) exclusively; nothing else in the schema needs it
 *  yet. */
export type SettingType = 'string' | 'number' | 'boolean' | 'enum' | 'stringArray';

export interface SettingDef<T> {
  readonly key: string;
  readonly type: SettingType;
  readonly default: T;
  /** Shown as the setting's description. */
  readonly description: TextRef;
  readonly enum?: readonly string[];
  readonly minimum?: number;
  readonly maximum?: number;
  readonly scope?: 'window' | 'resource';
  /** G18 D10: `"repo"` is a key stored server-side, per repository, edited from the git-ui
   *  RepoSettingsDialog. */
  readonly source?: 'repo';
}

export const SETTINGS = {
  // kiraSpace.git.path is server-owned and has no entry here. Its home is kira.db's `settings` table, surfaced in Kira
  // Studio's "Git" settings section: it answers "where is the git binary on this machine", not a per-repo fact.
  //
  // The keys below live in a per-repo table (storage/repos.GitRepoSettingsRepo), edited from git-ui's RepoSettingsDialog;
  // `source: 'repo'` marks each as server-owned.
  // Which git host supplies change-request status for this repository: `auto` detects it from the origin remote, `off` makes
  // no host call, no cache fill and no badge (lookups answer {kind:'disabled'}), anything else is a provider id from
  // `gitHost.providers`.
  'kiraSpace.gitHost.provider': {
    key: 'kiraSpace.gitHost.provider',
    type: 'string',
    default: 'auto',
    description: { key: 'git.settings.gitHostProvider.description' },
    source: 'repo',
  },
  'kiraSpace.graph.pageSize': {
    key: 'kiraSpace.graph.pageSize',
    type: 'number',
    default: 5000,
    description: { key: 'git.settings.graphPageSize.description' },
    minimum: 100,
    maximum: 50000,
    source: 'repo',
  },
  'kiraSpace.graph.scope': {
    key: 'kiraSpace.graph.scope',
    type: 'enum',
    default: 'all',
    description: { key: 'git.settings.graphScope.description' },
    enum: ['all', 'head'],
    source: 'repo',
  },
  'kiraSpace.review.baseCandidates': {
    key: 'kiraSpace.review.baseCandidates',
    type: 'stringArray',
    default: ['main', 'master'],
    description: { key: 'git.settings.reviewBaseCandidates.description' },
    source: 'repo',
  },
  'kiraSpace.pull.strategy': {
    key: 'kiraSpace.pull.strategy',
    type: 'enum',
    default: 'auto',
    enum: ['auto', 'ff-only', 'merge', 'rebase'],
    description: { key: 'git.settings.pullStrategy.description' },
    source: 'repo',
  },
  'kiraSpace.stash.includeUntracked': {
    key: 'kiraSpace.stash.includeUntracked',
    type: 'boolean',
    default: false,
    description: { key: 'git.settings.stashIncludeUntracked.description' },
    source: 'repo',
  },
  // G25 D10: the worktree prepare script and its own path pre-fill — two more `source: 'repo'`
  // leaves, same table, same dialog. The script is written only by Kira Space (P172);
  // repoSettings.set refuses it from any client.
  'kiraSpace.worktree.prepareScript': {
    key: 'kiraSpace.worktree.prepareScript',
    type: 'string',
    default: '',
    description: { key: 'git.settings.worktreePrepareScript.description' },
    source: 'repo',
  },
  'kiraSpace.worktree.basePath': {
    key: 'kiraSpace.worktree.basePath',
    type: 'string',
    default: '',
    description: { key: 'git.settings.worktreeBasePath.description' },
    source: 'repo',
  },
  'kiraSpace.stash.showInGraph': {
    key: 'kiraSpace.stash.showInGraph',
    type: 'boolean',
    default: true,
    description: { key: 'git.settings.stashShowInGraph.description' },
    source: 'repo',
  },
  // The one new leaf this phase adds — read CLIENT-SIDE ONLY (the server never consults it, so a
  // stale or absent value can only ever produce the old CheckoutDialog, never an unexpected
  // write). One behaviour, one switch: no separate setting for auto-detach — that route is
  // announced loudly enough on its own that a preference would be solving a visibility problem
  // with a switch.
  'kiraSpace.checkout.autoStash': {
    key: 'kiraSpace.checkout.autoStash',
    type: 'boolean',
    default: true,
    description: { key: 'git.settings.checkoutAutoStash.description' },
    source: 'repo',
  },
} as const satisfies Record<string, SettingDef<unknown>>;

export type SettingKey = keyof typeof SETTINGS;

const SETTING_KEYS = Object.keys(SETTINGS) as readonly SettingKey[];

/** The set of legal values for a def, derived from its `type`/`enum` rather than its `default` —
 *  `default`'s own literal type (e.g. exactly `5000`) is one legal value, not the type. */
type ValueOfDef<D extends SettingDef<unknown>> = D['type'] extends 'string'
  ? string
  : D['type'] extends 'boolean'
    ? boolean
    : D['type'] extends 'number'
      ? number
      : D['type'] extends 'stringArray'
        ? readonly string[]
        : D['enum'] extends readonly (infer E)[]
          ? E
          : never;

export type SettingValue<K extends SettingKey> = ValueOfDef<(typeof SETTINGS)[K]>;

export type Settings = { readonly [K in SettingKey]: SettingValue<K> };

function isSettingKey(key: string): key is SettingKey {
  return Object.hasOwn(SETTINGS, key);
}

/** The canonical default for every key, straight from `SETTINGS` — the single cast below just
 *  restates what `SETTINGS`'s own `satisfies` clause already guarantees element-by-element. */
export function defaultSettings(): Settings {
  // `as unknown as Settings`: once a `stringArray` key's value type is a literal array tuple
  // (`readonly ["main", "master"]`), TypeScript's "sufficient overlap" check on a direct `as
  // Settings` no longer holds against `Object.fromEntries`'s inferred `{[k: string]: ...}`
  // shape, even though every member is in fact assignable — the same guarantee `SETTINGS`'s own
  // `satisfies` clause already establishes element-by-element.
  return Object.fromEntries(
    SETTING_KEYS.map((key) => [key, SETTINGS[key].default]),
  ) as unknown as Settings;
}

export interface CoerceProblem {
  readonly key: string;
  readonly reason: 'unknownKey' | 'wrongType' | 'outOfRange' | 'unknownEnumMember';
}

export interface CoerceResult {
  readonly settings: Settings;
  readonly problems: readonly CoerceProblem[];
}

type CoerceOne =
  | { readonly ok: true; readonly value: unknown }
  | { readonly ok: false; readonly reason: CoerceProblem['reason'] };

function coerceOne(def: SettingDef<unknown>, value: unknown): CoerceOne {
  switch (def.type) {
    case 'string':
      return typeof value === 'string' ? { ok: true, value } : { ok: false, reason: 'wrongType' };
    case 'boolean':
      return typeof value === 'boolean' ? { ok: true, value } : { ok: false, reason: 'wrongType' };
    case 'number': {
      if (typeof value !== 'number' || !Number.isFinite(value)) {
        return { ok: false, reason: 'wrongType' };
      }
      if (def.minimum !== undefined && value < def.minimum)
        return { ok: false, reason: 'outOfRange' };
      if (def.maximum !== undefined && value > def.maximum)
        return { ok: false, reason: 'outOfRange' };
      return { ok: true, value };
    }
    case 'enum': {
      if (typeof value !== 'string') return { ok: false, reason: 'wrongType' };
      const members: readonly string[] | undefined = def.enum;
      assert(members !== undefined, `SETTINGS[${def.key}]: type "enum" without an enum list`);
      if (!members.includes(value)) return { ok: false, reason: 'unknownEnumMember' };
      return { ok: true, value };
    }
    case 'stringArray': {
      // Never-partly-valid, exactly like every other type: one non-string member and the
      // WHOLE array falls back to the default, rather than silently dropping just that member.
      if (!Array.isArray(value) || !value.every((v) => typeof v === 'string')) {
        return { ok: false, reason: 'wrongType' };
      }
      return { ok: true, value };
    }
  }
}

/**
 * Never throws and never returns a partly-valid object: a wrong type, an out-of-range number
 * or an unknown enum member falls back to that key's default and is reported in
 * `problems`, which the host logs. A user with `"pageSize": "lots"` in their settings.json gets
 * a working panel and a log line, not a dead one.
 */
export function coerceSettings(raw: Readonly<Record<string, unknown>>): CoerceResult {
  const settings = defaultSettings() as Record<string, unknown>;
  const problems: CoerceProblem[] = [];

  for (const rawKey of Object.keys(raw)) {
    if (!isSettingKey(rawKey)) {
      problems.push({ key: rawKey, reason: 'unknownKey' });
      continue;
    }
    const outcome = coerceOne(SETTINGS[rawKey], raw[rawKey]);
    if (outcome.ok) {
      settings[rawKey] = outcome.value;
    } else {
      problems.push({ key: rawKey, reason: outcome.reason });
    }
  }

  return { settings: settings as Settings, problems };
}

/** The seven keys `source: 'repo'` marks — exactly the settings
 * `RepoSettingsDialog.vue`/`RepoSettingsState` show/carry, and the eight keys the migration
 * covers minus `kiraSpace.git.path` (which never lived in this schema). Schema-driven
 * rather than a hand-maintained list in `git-ui`, the same "one schema, one place" reason this
 * dialog is schema.ts's second consumer at all. */
export function repoSettingKeys(): readonly SettingKey[] {
  return SETTING_KEYS.filter((key) => SETTINGS[key].source === 'repo');
}
