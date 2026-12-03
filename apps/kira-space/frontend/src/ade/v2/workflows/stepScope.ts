import { type InjectionKey, inject, provide } from 'vue';

/** Where an inspector edits a step: the library or one workflow. Library steps cannot skip, route,
 * or pick a review implementer. */
export type StepScope = 'library' | 'workflow';

const KEY: InjectionKey<StepScope> = Symbol('adeStepScope');

export function provideStepScope(scope: StepScope): void {
  provide(KEY, scope);
}

export function useStepScope(): StepScope {
  return inject(KEY, 'workflow');
}
