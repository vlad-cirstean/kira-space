import type { MessageKey } from '@theme/i18n';
import type { StepMark } from '../wire';

// `text` is the canonical bracket mark of the step list text.
export const STEP_MARKS: Record<
  StepMark,
  { text: string; icon: string; tone: string; label: MessageKey }
> = {
  current: {
    text: '[>]',
    icon: 'arrow-right',
    tone: 'text-info',
    label: 'space.ade.timeline.mark.current.status',
  },
  done: {
    text: '[x]',
    icon: 'check',
    tone: 'text-ok',
    label: 'space.ade.timeline.mark.done.status',
  },
  partial: {
    text: '[~]',
    icon: 'pie-chart',
    tone: 'text-info',
    label: 'space.ade.timeline.mark.partial.status',
  },
  failed: {
    text: '[!]',
    icon: 'error',
    tone: 'text-error',
    label: 'space.ade.timeline.mark.failed.status',
  },
  skipped: {
    text: '[-]',
    icon: 'circle-slash',
    tone: 'text-muted-foreground',
    label: 'space.ade.timeline.mark.skipped.status',
  },
  added: {
    text: '[+]',
    icon: 'add',
    tone: 'text-info',
    label: 'space.ade.timeline.mark.added.status',
  },
  pending: {
    text: '[ ]',
    icon: 'circle-outline',
    tone: 'text-muted-foreground',
    label: 'space.ade.timeline.mark.pending.status',
  },
};
