import type { TextPart } from '@theme/varText';

type ResultLike = { id: string; ok: boolean; description: string };

/** True for no results or the implicit done/failed pair; mirrors Go `agentmcp.IsImplicit`. */
function isImplicit(results: readonly ResultLike[]): boolean {
  return (
    results.length === 0 ||
    (results.length === 2 &&
      results[0]?.id === 'done' &&
      !!results[0].ok &&
      !results[0].description &&
      results[1]?.id === 'failed' &&
      !results[1].ok &&
      !results[1].description)
  );
}

/** Vars of `headless.finishStep.suffix`; the text renders in Go. Keys stay alphabetical, as
 * the Go flow tests write the UI fixtures. */
export function finishVars(results: readonly ResultLike[]): Record<string, unknown> {
  return {
    implicit: isImplicit(results),
    results: results.map((r) => ({ description: r.description, id: r.id, ok: r.ok })),
  };
}

export function previewPlain(
  parts: readonly { text: string; var: string; value: string }[],
): string {
  return parts.map((p) => (p.var === '' ? p.text : p.value)).join('');
}

export function previewTextParts(
  parts: readonly { text: string; var: string; value: string }[],
): TextPart[] {
  return parts.map((p) => (p.var === '' ? p.text : { name: p.var, value: p.value }));
}

const MAX_BRANCH_SLUG = 40;

/** Mirrors Go `slug` (internal/ade/setup.go). */
export function branchSlug(title: string): string {
  const out = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, MAX_BRANCH_SLUG)
    .replace(/-+$/g, '');
  return out === '' ? 'task' : out;
}

export interface RunMessageInput {
  title: string;
  jira: { key: string; url: string } | null;
  step: { name: string; prompt: string; results: readonly ResultLike[] };
  stepNumber: number;
  stepCount: number;
  /** The task has no mine branch: the step runs in the task folder. */
  noRepo?: boolean;
}

/** Per-run placeholders (`{repo}` `{branch}` `{worktree}`) stay literal for the server to
 * fill. */
export function runMessageVars(i: RunMessageInput): Record<string, unknown> {
  const first = i.step;
  const jira = i.jira?.key ?? '';
  const prompt = first.prompt
    .replaceAll('{task}', i.title)
    .replaceAll('{jira}', jira)
    .replace(/\n+$/, '');
  return {
    branch: '{branch}',
    context: [],
    extra: '',
    finish: finishVars(first.results),
    jiraKey: jira,
    jiraURL: i.jira?.url ?? '',
    message: '',
    repo: i.noRepo ? '' : '{repo}',
    stepCount: i.stepCount,
    stepName: first.name,
    stepNumber: i.stepNumber,
    stepPrompt: prompt,
    title: i.title,
    worktree: '{worktree}',
  };
}

/** The dialog shows the trailing blank line, finish instruction and newline read-only. */
export function editablePart(rendered: string, suffix: string): string {
  const tail = `\n\n${suffix}\n`;
  return (rendered.endsWith(tail) ? rendered.slice(0, -tail.length) : rendered).replace(/\n+$/, '');
}
