import { useQuery } from '@tanstack/vue-query';
import type { MaybeRefOrGetter } from 'vue';
import { toValue } from 'vue';
import type { ExecToolsResult } from '../../state/execToolsDomain';
import { control } from '../bridge/control';

// Install status is live: a terminal install must show on next open.
export function useExecTools(enabled: MaybeRefOrGetter<boolean>) {
  return useQuery<ExecToolsResult>({
    queryKey: ['execTools'],
    queryFn: () => control.dbMcpExecTools(),
    staleTime: 0,
    enabled: () => toValue(enabled),
  });
}
