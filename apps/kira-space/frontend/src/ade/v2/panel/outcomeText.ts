import { t } from '@theme/i18n';
import type { Run } from '../wire';

export function outcomeText(run: Run, title: string, state: string): string {
  const o = run.outcome;
  const head = { title, state };
  const lines = [
    o?.reason
      ? t('space.ade.outcome.copy.headReason.label', { ...head, reason: o.reason })
      : t('common.withDetail.label', { first: head.title, second: head.state }),
  ];
  if (o) {
    lines.push(
      t(
        o.reported ? 'space.ade.outcome.endedByReported.label' : 'space.ade.outcome.endedBy.label',
        { source: o.source },
      ),
    );
  }
  return lines.join('\n');
}
