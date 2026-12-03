import type { StepResult } from '../wire';

// Pure mirror of Go `adewire/results.go`: the default results of a step with none declared.

export const DEFAULT_MAX_RETURNS = 3;
export const MAX_RETURNS = 10;

export function defaultRoute(ok: boolean): string {
  return ok ? 'next' : 'stop';
}

export function reviewDefaultResults(): StepResult[] {
  return [
    { id: 'approved', ok: true, description: '', next: 'next', loop: false },
    { id: 'rejected', ok: false, description: '', next: 'stop', loop: false },
  ];
}

export function defaultResults(): StepResult[] {
  return [
    { id: 'done', ok: true, description: '', next: 'next', loop: false },
    { id: 'failed', ok: false, description: '', next: 'stop', loop: false },
  ];
}
