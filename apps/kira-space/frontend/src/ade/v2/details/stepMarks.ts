import type { MessageKey } from '@theme/i18n';
import type { StepMark } from '../wire';

// `text` is the canonical bracket mark of the step list text; `label` is the accessible state name,
// sr-only: icon and tone carry the state.
export const STEP_MARKS: Record<
  StepMark,
  { text: string; icon: string; tone: string; label: MessageKey; dim: boolean }
> = {
  current: {
    text: '[>]',
    icon: 'arrow-right',
    tone: 'text-info',
    label: 'common.picker.current.label',
    dim: false,
  },
  done: {
    text: '[x]',
    icon: 'check',
    tone: 'text-ok',
    label: 'common.done.status',
    dim: false,
  },
  partial: {
    text: '[~]',
    icon: 'pie-chart',
    tone: 'text-warn',
    label: 'space.ade.timeline.mark.partial.status',
    dim: false,
  },
  failed: {
    text: '[!]',
    icon: 'error',
    tone: 'text-error',
    label: 'common.state.failed.status',
    dim: false,
  },
  skipped: {
    text: '[-]',
    icon: 'circle-slash',
    tone: 'text-muted-foreground',
    label: 'common.skipped.status',
    dim: true,
  },
  added: {
    text: '[+]',
    icon: 'add',
    tone: 'text-info',
    label: 'common.added.status',
    dim: false,
  },
  pending: {
    text: '[ ]',
    icon: 'circle-outline',
    tone: 'text-muted-foreground',
    label: 'common.state.pending.status',
    dim: true,
  },
};
