import type { Exemption } from './allowlist';
import type { OwnershipPair } from './ownership';

/** Permanent check-copy exemptions: text the guard flags that is not user-facing wording. */
export const EXEMPTIONS: readonly Exemption[] = [
  {
    rule: 'U67',
    path: 'packages/shared/protocol/frame.ts',
    reason: 'protocol decode diagnostic, same class as backend error text (P266)',
  },
  {
    rule: 'U64',
    path: 'apps/kira-space/frontend/src/ade/v2/AdeActivityIcon.vue',
    reason: '`z` is the waiting-on-monitor glyph, not text',
  },
  {
    rule: 'U64',
    path: 'packages/workbench/src/automations/run/RunPreview.vue',
    reason: '`--tools` and `--allowedTools` are claude CLI flag names, shown as the command line',
  },
  {
    rule: 'U67',
    path: 'packages/theme/src/components/ui/sonner/Sonner.vue',
    reason:
      '`title` and `description` are vue-sonner class slots holding Tailwind classes, not text',
  },
];

/** U182 pairs: a module that hosts another module's UI reads that module's keys. */
export const OWNERSHIP_PAIRS: readonly OwnershipPair[] = [
  {
    module: 'mobile',
    prefix: 'space.',
    reason: 'the phone app renders the Space screens with Space wording',
  },
  {
    module: 'mobile',
    prefix: 'automations.',
    reason: 'the phone lists script runs with Automations wording',
  },
  {
    module: 'mobile',
    prefix: 'docker.',
    reason: 'the phone names why Docker is unavailable with the Docker screen wording',
  },
  {
    module: 'space',
    prefix: 'git.',
    reason: 'ADE hosts git-ui review comments and git operations',
  },
];
