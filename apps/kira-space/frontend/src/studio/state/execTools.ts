import { useQuery } from '@tanstack/vue-query';
import type { MaybeRefOrGetter } from 'vue';
import { toValue } from 'vue';
import type { ExecToolsResult } from '../../state/execToolsDomain';
import { control } from '../bridge/control';

// Install status is live: an install in a terminal must show on the next open or refresh.
export function useExecTools(enabled: MaybeRefOrGetter<boolean>) {
  return useQuery<ExecToolsResult>({
    queryKey: ['execTools'],
    queryFn: () => control.dbMcpExecTools(),
    staleTime: 0,
    enabled: () => toValue(enabled),
  });
}
