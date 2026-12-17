import { t } from '@theme/i18n';
import type { LaunchSandbox, SandboxCoverage, SandboxDenial } from '../wire';

// The task's sandbox as a chip: what the owner set and whether this machine enforces it. One text
// source for the desktop chip and the phone.

type Coverage = SandboxCoverage['access'];

export interface SandboxRow {
  label: string;
  value: string;
  /** `null` for a setting that is not active. */
  coverage: Coverage | null;
}

export interface SandboxChipModel {
  label: string;
  access: LaunchSandbox['access'];
  network: LaunchSandbox['network'];
  /** `advisory` when any active setting is only asked of the agent. */
  coverage: Coverage;
  denied: boolean;
  rows: SandboxRow[];
}

/** One line for a standing sandbox refusal. */
export function denialText(d: Pick<SandboxDenial, 'op' | 'target'>): string {
  return t('space.ade.timeline.kind.sandboxDenied.label', { op: d.op, target: d.target });
}

export function coverageText(c: Coverage): string {
  return t(`space.ade.sandbox.coverage.${c}.label`);
}

function accessText(a: LaunchSandbox['access']): string {
  return a === 'off' ? t('common.off.status') : t(`space.ade.taskLaunch.sandbox.${a}.label`);
}

function networkValue(s: LaunchSandbox): string {
  if (s.network === 'on') return t('space.ade.taskLaunch.sandbox.networkOn.label');
  if (s.network === 'allowlist' && s.hosts.length > 0) return s.hosts.join(', ');
  return t('space.ade.taskLaunch.sandbox.networkOff.label');
}

function networkPart(s: LaunchSandbox): string | null {
  if (s.network === 'off') return t('space.ade.sandbox.chip.noNetwork.label');
  if (s.network === 'allowlist')
    return t('space.ade.sandbox.chip.hosts.label', { count: s.hosts.length });
  return null;
}

/** `null` when the access is off and no denial stands. A missing coverage counts as advisory. */
export function sandboxChip(
  sandbox: LaunchSandbox,
  coverage: SandboxCoverage | undefined,
  denial: SandboxDenial | null,
): SandboxChipModel | null {
  if (sandbox.access === 'off' && !denial) return null;
  const of = (k: keyof SandboxCoverage): Coverage => coverage?.[k] ?? 'advisory';
  const net = networkPart(sandbox);
  const advisory =
    of('access') === 'advisory' ||
    (sandbox.network !== 'on' && of('network') === 'advisory') ||
    (sandbox.harden && of('harden') === 'advisory');
  const parts = [
    accessText(sandbox.access),
    net,
    advisory ? t('space.ade.sandbox.chip.advisory.label') : null,
  ].filter((p): p is string => p !== null);
  return {
    label: parts.join(' · '),
    access: sandbox.access,
    network: sandbox.network,
    coverage: advisory ? 'advisory' : 'enforced',
    denied: denial !== null,
    rows: [
      {
        label: t('space.ade.sandbox.rows.access.label'),
        value: accessText(sandbox.access),
        coverage: of('access'),
      },
      {
        label: t('common.field.network.label'),
        value: networkValue(sandbox),
        coverage: sandbox.network === 'on' ? null : of('network'),
      },
      {
        label: t('space.ade.sandbox.rows.harden.label'),
        value: sandbox.harden ? t('space.ade.sandbox.rows.on.label') : t('common.off.status'),
        coverage: sandbox.harden ? of('harden') : null,
      },
    ],
  };
}
