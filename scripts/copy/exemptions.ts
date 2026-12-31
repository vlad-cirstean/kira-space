import type { Exemption } from './allowlist';
import type { OwnershipPair } from './ownership';

/** Permanent check-copy exemptions: text the guard flags that is not user-facing wording. */
export const EXEMPTIONS: readonly Exemption[] = [
  {
    rule: 'U64',
    path: 'apps/kira-space/frontend/src/ade/v2/AdeActivityIcon.vue',
    reason: '`z` is the waiting-on-monitor glyph, not text',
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
    module: 'mobile',
    prefix: 'git.review.comments.',
    reason: 'the phone shows review comment threads with the review window wording',
  },
  {
    module: 'space',
    prefix: 'git.',
    reason: 'ADE hosts git-ui review comments and git operations',
  },
];
