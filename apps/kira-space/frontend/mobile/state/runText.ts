import { formatElapsed } from '@theme/format';
import { t } from '@theme/i18n';
import type { PhoneRunLine } from './usePhoneBoard';

/** `Running · 2m`: the run state and how long it ran, or has been running. */
export function runText(run: PhoneRunLine, nowMs: number): string {
  const end = run.finishedAt ?? (run.state === 'running' ? nowMs : null);
  if (run.startedAt === null || end === null) return run.label;
  return t('common.dotPair.label', {
    first: run.label,
    second: formatElapsed(end - run.startedAt),
  });
}
