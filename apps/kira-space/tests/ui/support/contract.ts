import { resolve } from 'node:path';
import { type ContractOptions, createContract } from '@workbench/testing/ui/contract';

// Fixtures the Go flow tests write and assert: apps/kira-space/tests/contract/<scenario>.json.
export const contract = createContract(resolve(__dirname, '../../contract'));

/**
 * A recorded `HttpService.Send` answer. Its flow test omits `body` and `headers`, which the wire
 * always carries, so an empty one of each stands in.
 */
export const sendAnswer = (scenario: string, options?: ContractOptions<object>) => ({
  body: '',
  headers: [],
  ...contract<object>(scenario, 'HttpService.Send', options),
});
