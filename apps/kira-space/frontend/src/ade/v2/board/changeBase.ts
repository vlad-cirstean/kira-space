import type { TextPart } from '@theme/varText';
import type { BranchRowModel, CardModel } from '../plan/usePlanModel';
import type { Board } from '../wire';
import type { BranchGraph } from './branchGraph';
import { baseOf, type RebaseAct, rebaseActs } from './rebaseActions';

export interface ChangeBaseChoice {
  branchId: string;
  label: string;
  tip: readonly TextPart[];
  parts: readonly TextPart[];
  disabled: boolean;
  act: RebaseAct;
}

interface Ctx {
  graph: BranchGraph;
  after: ReadonlyMap<string, { id: string; file: string }>;
  board: Pick<Board, 'repos'>;
}

export function changeBaseChoices(card: CardModel, c: Ctx): ChangeBaseChoice[] {
  return card.rows.flatMap((row: BranchRowModel) => {
    const mainName =
      c.board.repos.find((r) => r.codeRepoId === row.branch.codeRepoId)?.mainName ?? '';
    const act = rebaseActs({
      branch: row.branch,
      graph: c.graph,
      after: c.after,
      runs: card.task.runs,
      mainName,
    }).find((a) => a.kind === 'changeBase');
    if (!act) return [];
    return [
      {
        branchId: row.id,
        label: `${row.repo} · ${row.name}`,
        tip: act.tip,
        parts: [
          `${row.repo} · ${row.name} · `,
          { name: 'base', value: baseOf(row.branch, c.graph, mainName), kind: 'branch' },
        ],
        disabled: act.disabled,
        act,
      },
    ];
  });
}
