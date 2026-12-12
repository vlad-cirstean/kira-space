import type { Locator } from '@playwright/test';

// The canonical step text, parsed once for the desktop and phone specs, and the rendered rail read
// back into the same shape, so one comparison covers both.

export interface StepLine {
  depth: number;
  path: string;
  mark: string;
  n: string;
  name: string;
  repeats: string;
  progress: string;
  onFail: string;
  reason: string;
}

const LINE =
  /^( *)(\[.\]) (\d+) (.+?)(?: {2}x(\d+))?(?: {2}\((\d+\/\d+)\))?(?: {2}\(if fails: (.+?)\))?(?: {2}\((.+)\))?$/;

/** `    [~] 2 e2e  (3/4)  (reason)` per line; the final `Substeps: 2/4` line is the total. */
export function parseStepsText(text: string): { lines: StepLine[]; total: string } {
  const lines: StepLine[] = [];
  const counts: number[] = [];
  let total = '';
  for (const raw of text.split('\n')) {
    const sub = /^Substeps: (\d+\/\d+)$/.exec(raw);
    if (sub) {
      total = sub[1] ?? '';
      continue;
    }
    const m = LINE.exec(raw);
    if (!m) throw new Error(`unparsable step line: ${raw}`);
    const depth = (m[1] ?? '').length / 4;
    counts.length = depth + 1;
    counts[depth] = Number(m[3]);
    lines.push({
      depth,
      path: counts.join('.'),
      mark: m[2] ?? '',
      n: m[3] ?? '',
      name: m[4] ?? '',
      repeats: m[5] ?? '1',
      progress: m[6] ?? '',
      onFail: m[7] ?? '',
      reason: m[8] ?? '',
    });
  }
  return { lines, total };
}

/** The rendered rail items (every depth, document order) in the shape of `parseStepsText`. */
export async function renderedSteps(items: Locator): Promise<StepLine[]> {
  return items.evaluateAll((els) =>
    els.map((el) => ({
      depth: Number(el.getAttribute('data-depth')),
      path: el.getAttribute('data-path') ?? '',
      mark: el.getAttribute('data-mark') ?? '',
      n: el.getAttribute('data-n') ?? '',
      name: el.querySelector('[data-testid="ade-step-rail-name"]')?.textContent?.trim() ?? '',
      // the text prints a count only above one
      repeats: String(Math.max(1, Number(el.getAttribute('data-repeats')))),
      progress: el.getAttribute('data-progress') ?? '',
      onFail: el.getAttribute('data-on-fail') ?? '',
      reason: el.getAttribute('data-reason') ?? '',
    })),
  );
}
