import type { ApprovalItem } from '@shared/domain/approvals';
import { type Component, type InjectionKey, inject, provide } from 'vue';

export interface ApprovalRisk {
  text: string;
  tone: 'warn' | 'neutral' | 'error';
  testid?: string;
  /** Full detail behind the short tag. */
  tooltip?: string;
  /** Extra attributes on the tag (a `data-*` a spec reads). */
  attrs?: Record<string, string>;
}

export interface ApprovalVerdict {
  label: string;
  tone: 'ok' | 'warn' | 'error' | 'neutral';
  hue?: 'explain' | 'read' | 'write' | 'schema' | 'delete';
  icon: string;
  lock?: boolean;
  tooltip?: string;
  facts?: {
    text: string;
    tone: 'ok' | 'warn' | 'neutral' | 'caution';
    icon: string;
    tooltip?: string;
    /** Replaces the default `approval-fact` testid. */
    testid?: string;
  }[];
}

export interface ApprovalWherePart {
  text: string;
  /** Names the part (`data-part` on it): host, database, namespace, environment. */
  label?: string;
  /** Drawn as a chip. */
  chip?: boolean;
  /** Data font (host, path, folder). */
  data?: boolean;
  /** A connection colour: a dot before a chip's text. */
  color?: string;
}

/** Components take `{ item }`; `content` and `footerAction` may emit `options`. The card falls
 * back to `operation` when `verdict` is absent. */
export interface ApprovalKindDef {
  content: Component;
  /** The operation word: the badge when `verdict` is absent. */
  operation: (item: ApprovalItem) => string;
  /** The badge row: kind badge and facts. */
  verdict?: (item: ApprovalItem) => ApprovalVerdict;
  targetIcon?: Component;
  where?: (item: ApprovalItem) => ApprovalWherePart[];
  risks?: (item: ApprovalItem) => ApprovalRisk[];
  /** Defaults to the origin (client, folder, task, step, source). */
  requester?: (item: ApprovalItem) => string;
  details?: Component;
  /** `content` draws its own `ApprovalBox` per section; the card adds no frame. */
  sections?: boolean;
  footerAction?: Component;
  /** The target is data (host, path): data font. */
  targetData?: boolean;
  /** The surface preloads Monaco as the dialog opens, so the editor does not pop in; absent for
   * a kind with no editor. */
  monaco?: boolean;
  /** Declared by the agent, kept as secrets. */
  requiredInputs?: (item: ApprovalItem) => { name: string; label: string }[];
  /** Button words when Approve/Deny do not fit (Send/Withhold, Accept/Reject). */
  labels?: (item: ApprovalItem) => { approve: string; deny: string };
}

export type ApprovalKinds = Record<string, ApprovalKindDef>;

const approvalKindsKey: InjectionKey<ApprovalKinds> = Symbol('approvalKinds');

export function provideApprovalKinds(kinds: ApprovalKinds): void {
  provide(approvalKindsKey, kinds);
}

export function useApprovalKinds(): ApprovalKinds {
  return inject(approvalKindsKey, {});
}

export function useApprovalKind(kind: string): ApprovalKindDef | undefined {
  return useApprovalKinds()[kind];
}
