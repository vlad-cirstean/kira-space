import { useQuery, useQueryClient } from '@tanstack/vue-query';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, onScopeDispose } from 'vue';
import { type AgentUsageSnapshot, control } from '../bridge/index';
import { useModeStore } from './mode';
import { useSettingsStore } from './settings';

const agentUsageKey = ['agentUsage'] as const;

// Claude Code limits snapshot. Server state via TanStack Query; Go pushes each change into the
// cache. The 60 s poll covers a rate-limited push.
export function useAgentUsage() {
  const mode = useModeStore();
  const settings = useSettingsStore();
  const queryClient = useQueryClient();
  const enabled = computed(() => mode.active === 'ade' && settings.agent.usageEnabled);

  const stop = control.onAgentUsage((snapshot: AgentUsageSnapshot) => {
    queryClient.setQueryData(agentUsageKey, snapshot);
  });
  onScopeDispose(stop);

  return useQuery({
    queryKey: agentUsageKey,
    queryFn: () => control.agentUsageGet(),
    enabled,
    refetchInterval: TIMING.pollSlow,
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}
