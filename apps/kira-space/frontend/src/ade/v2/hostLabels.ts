import { type HostWordsSource, hostWords, t } from '@theme/i18n';
import { computed } from 'vue';
import { useGitHostProviders } from './readQueries';
import type { HostInfo, HostLink } from './wire';

/** Several providers join with " or " in registration order. */
export function useHostLabels() {
  const providers = useGitHostProviders();
  const list = computed<readonly HostInfo[]>(() => providers.data.value?.providers ?? []);
  const joined = (pick: (p: HostWordsSource) => string): string =>
    list.value.length > 0 ? list.value.map(pick).join(' or ') : pick(hostWords(null));
  const infoOf = (provider: string): HostInfo | null =>
    list.value.find((p) => p.id === provider) ?? null;

  const labels = computed(() => joined((p) => p.label));
  const shorts = computed(() => joined((p) => p.changeRequestShort));
  const shortOf = (link: HostLink): string => hostWords(infoOf(link.provider)).changeRequestShort;
  const factOf = (link: HostLink): string =>
    link.kind === 'changeRequest'
      ? `${shortOf(link)} ${link.ref}`
      : t('space.common.issue.label', { ref: link.ref });
  const chipOf = (link: HostLink | null): string =>
    link === null
      ? ''
      : link.kind === 'changeRequest'
        ? shortOf(link)
        : t('space.ade.taskTab.issue.label');

  return { labels, shorts, infoOf, shortOf, factOf, chipOf };
}
