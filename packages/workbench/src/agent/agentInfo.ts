import type { AgentEntry, AgentInfo } from '@shared/domain/agent';
import { type QueryClient, useQuery, useQueryClient } from '@tanstack/vue-query';
import { setMessageDefaults, t } from '@theme/i18n';
import { computed, type InjectionKey, inject, watch } from 'vue';

// Client side of the bound AgentService: provider names, models and optional roles. Server state; a
// settings save that can change the provider invalidates it.

/** The calls the app bridge provides. */
export interface AgentControl {
  agentInfo(): Promise<AgentInfo>;
  agentInfoFor(id: string): Promise<AgentInfo>;
  agentList(): Promise<AgentEntry[]>;
}

export const agentControlKey: InjectionKey<AgentControl> = Symbol('agentControl');

function useAgentControl(): AgentControl {
  const control = inject(agentControlKey);
  if (!control) throw new Error('agentControlKey is not provided');
  return control;
}

const INFO_KEY = ['agent', 'info'];

/** Shown until the bound call answers: a neutral name, no models. */
function pendingAgent(): AgentInfo {
  const name = t('common.origin.agent.label');
  return {
    id: '',
    label: name,
    productLabel: name,
    command: name.toLowerCase(),
    headlessLabel: `${name.toLowerCase()} -p`,
    models: [],
    defaultModel: '',
    hooks: false,
    usage: false,
  };
}

/** Drops the cached provider facts; the next read asks Go again. */
function invalidateAgentInfo(queryClient: QueryClient): Promise<void> {
  return queryClient.invalidateQueries({ queryKey: ['agent'] });
}

/** The names a catalog message takes as {agent}, {product}, {headless} and {command}. */
function agentMessageParams(info: AgentInfo): Record<string, string> {
  return {
    agent: info.label,
    product: info.productLabel,
    headless: info.headlessLabel,
    command: info.command,
  };
}

/** The active provider. `info` is never undefined: it is pendingAgent() until the first answer. */
function useAgentInfo(control: AgentControl = useAgentControl()) {
  const query = useQuery({ queryKey: INFO_KEY, queryFn: () => control.agentInfo() });
  const info = computed(() => query.data.value ?? pendingAgent());
  return { info, query };
}

/** Feeds the active provider's names to every catalog message; call once in the app root. A
 * `provider` change refetches. */
export function useAgentMessageDefaults(
  provider: () => string | undefined,
  control: AgentControl = useAgentControl(),
): void {
  const queryClient = useQueryClient();
  const { info } = useAgentInfo(control);
  watch(info, (i) => setMessageDefaults(agentMessageParams(i)), { immediate: true });
  watch(provider, () => void invalidateAgentInfo(queryClient));
}
