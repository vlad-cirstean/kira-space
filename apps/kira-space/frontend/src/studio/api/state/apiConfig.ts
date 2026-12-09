import type { ApiConfigView, ApiSecretOwner } from '@shared/domain/apiConfig';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { queryClient } from '@workbench/state/queryClient';
import { control } from '../../bridge/control';
import { apiAgentAccessQueryOptions, apiConfigKey, apiConfigQueryOptions } from './apiQueries';

// Api config file validity and referenced secret names. Never carries a value.
export function useApiConfig() {
  return useQuery(apiConfigQueryOptions(), queryClient);
}

// Environments sharing variables with agents: names and allowed hosts, never a value.
export function useApiAgentAccess() {
  return useQuery(apiAgentAccessQueryOptions(), queryClient);
}

export function useSetApiSecret() {
  return useMutation(
    {
      mutationFn: (args: { owner: ApiSecretOwner; name: string; value: string }) =>
        control.apiConfigSetSecret(args.owner, args.name, args.value),
      // The variables hold the typed secret: keep no cached copy once unobserved.
      gcTime: 0,
      onSuccess: (view: ApiConfigView) => queryClient.setQueryData(apiConfigKey, view),
    },
    queryClient,
  );
}

export function useDeleteApiSecret() {
  return useMutation(
    {
      mutationFn: (args: { owner: ApiSecretOwner; name: string }) =>
        control.apiConfigDeleteSecret(args.owner, args.name),
      onSuccess: (view: ApiConfigView) => queryClient.setQueryData(apiConfigKey, view),
    },
    queryClient,
  );
}
