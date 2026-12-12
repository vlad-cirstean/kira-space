import { t } from '@theme/i18n';
import type { StepKind, Workflow, WorkflowStep } from '../wire';
import { DEFAULT_MAX_RETURNS, defaultResults, reviewDefaultResults } from './stepResults';
import { defaultSandbox } from './stepSandbox';

// Pure helpers behind the step form editor.

export const STEP_KINDS: readonly StepKind[] = ['agent', 'script', 'review', 'manual'];

export function runsOnLabel(value: string): string {
  if (value === 'once') return t('space.ade.workflows.runsOn.once.label');
  if (value === 'each repo') return t('space.ade.workflows.runsOn.each.label');
  if (value.startsWith('only '))
    return t('space.ade.workflows.runsOn.only.label', { name: value.slice(5) });
  return value;
}

export const PLACEHOLDER_TOKENS = '{task} {jira} {repo} {branch} {worktree}';
/** The tokens an outside-repo step has: no repo, no branch. */
export const PLACEHOLDER_TOKENS_OUTSIDE = '{task} {jira} {worktree}';

export function usesRepoTokens(text: string): boolean {
  return text.includes('{repo}') || text.includes('{branch}');
}

export function kindLabel(kind: StepKind): string {
  return t(`space.ade.workflows.kind.${kind}.option`);
}

/** The fields a kind owns at their defaults; the other kinds' fields hold their zero value. */
function kindDefaults(kind: StepKind): Omit<WorkflowStep, 'id' | 'name'> {
  const base: Omit<WorkflowStep, 'id' | 'name'> = {
    kind,
    status: '',
    skip: false,
    session: false,
    command: '',
    runsOn: '',
    outsideRepo: false,
    before: '',
    results: [],
    maxReturns: 0,
    timeout: '',
    prompt: '',
    allowedTools: [],
    dbMcp: kind === 'agent' || kind === 'review',
    smartScript: '',
    params: {},
    review: null,
    sandbox: defaultSandbox(),
    agent: '',
    settings: {},
  };
  if (kind === 'manual') return base;
  const automatic = { ...base, runsOn: 'each repo' as const, before: 'auto' as const };
  if (kind === 'review') {
    return {
      ...automatic,
      results: reviewDefaultResults(),
      review: { sendTo: 'implementer', implementer: '' },
    };
  }
  return {
    ...automatic,
    results: defaultResults(),
    maxReturns: DEFAULT_MAX_RETURNS,
    timeout: kind === 'script' ? '10m' : '1h',
  };
}

/** Step switched to `kind`: id, name, status, skip and `runs_on` stay; other fields reset to
 * defaults, except agent/review stage settings. */
export function withKind(step: WorkflowStep, kind: StepKind): WorkflowStep {
  if (step.kind === kind) return step;
  const fresh = kindDefaults(kind);
  const keepOutside = step.outsideRepo && (kind === 'agent' || kind === 'script');
  return {
    ...fresh,
    id: step.id,
    name: step.name,
    skip: step.skip,
    status: step.status,
    outsideRepo: keepOutside,
    runsOn: fresh.runsOn === '' || keepOutside ? '' : step.runsOn || fresh.runsOn,
    settings: kind === 'agent' || kind === 'review' ? step.settings : {},
  };
}

/** Whether changing the kind would drop typed content: a prompt, command or session prompt. */
export function hasContent(step: WorkflowStep): string {
  if (step.prompt) return step.kind === 'manual' ? 'sessionPrompt' : 'prompt';
  if (step.command) return 'command';
  return step.smartScript ? 'smartScript' : '';
}

export function parseTools(text: string): string[] {
  return text
    .split(/[,\n]/)
    .map((t) => t.trim())
    .filter(Boolean);
}

export function formatTools(tools: readonly string[]): string {
  return tools.join(', ');
}

export function cloneWorkflow(wf: Workflow): Workflow {
  return JSON.parse(JSON.stringify(wf)) as Workflow;
}
