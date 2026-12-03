// Renderer-only tree grouping: a pure transform of a fetched child list, no adapter change,
// NodeKind or path segment.
import type { ConnectionKind } from '@shared/domain/connection';
import type { NodeKind, TreeNode } from '@shared/domain/tree';
import { type MessageKey, t } from '@theme/i18n';
import { nodeKindLabel } from '../state/nodeKindLabel';

// The one place a kind gets a plural name (singular lives in nodeKindLabel); every NodeKind has an
// entry for the checkbox filter.
const PLURAL_KEYS: Record<NodeKind, MessageKey> = {
  connection: 'common.module.connections.label',
  database: 'studio.project.group.database.label',
  schema: 'studio.project.group.schema.label',
  table: 'studio.project.group.table.label',
  view: 'studio.project.group.view.label',
  matview: 'studio.project.group.matview.label',
  function: 'studio.project.group.function.label',
  sequence: 'studio.project.group.sequence.label',
  column: 'studio.common.columns.label',
  collection: 'studio.api.collections.title',
  namespace: 'studio.project.group.namespace.label',
  key: 'studio.browse.list.aria',
  topic: 'studio.project.group.topic.label',
  partition: 'studio.project.group.partition.label',
  consumerGroup: 'studio.project.group.consumerGroup.label',
  queue: 'studio.project.group.queue.label',
  bucket: 'studio.project.group.bucket.label',
  prefix: 'studio.project.group.prefix.label',
  object: 'studio.project.filtersDialog.objects.heading.label',
};

// MariaDB's and MySQL's `function` nodes include stored procedures, so they count as "routines".
function isRoutineKind(kind: NodeKind, connectionKind: ConnectionKind): boolean {
  return kind === 'function' && (connectionKind === 'mariadb' || connectionKind === 'mysql');
}

/**
 * Display label per node kind and connection kind: plural for a folder or checkbox row, singular
 * where one object is named.
 */
export function labelForKind(
  kind: NodeKind,
  connectionKind: ConnectionKind,
  form: 'singular' | 'plural' = 'plural',
): string {
  const routine = isRoutineKind(kind, connectionKind);
  if (form === 'singular')
    return routine ? t('studio.project.nodeKind.routine.label') : nodeKindLabel(kind);
  return t(routine ? 'studio.project.group.routine.label' : PLURAL_KEYS[kind]);
}

// Kinds that get their own folder, in render order; unnamed kinds are never grouped and keep
// position.
const GROUPED_KINDS: readonly { kind: NodeKind }[] = [
  { kind: 'view' },
  { kind: 'matview' },
  { kind: 'sequence' },
  { kind: 'function' },
  // Kafka follows the SQL rule: topics show first, ungrouped; only consumer groups folder, since a
  // folder around topics would bury them.
  { kind: 'consumerGroup' },
];

const GROUPED_KIND_SET = new Set(GROUPED_KINDS.map((g) => g.kind));

export function labelForGroup(kind: NodeKind, connectionKind: ConnectionKind): string {
  return labelForKind(kind, connectionKind, 'plural');
}

// Splits a filtered child list into [ungrouped, folders]: ungrouped in adapter order, then one
// folder per non-empty GROUPED_KINDS entry.
export function partitionChildren(nodes: TreeNode[]): {
  ungrouped: TreeNode[];
  groups: { kind: NodeKind; nodes: TreeNode[] }[];
} {
  const ungrouped: TreeNode[] = [];
  const byKind = new Map<NodeKind, TreeNode[]>();
  for (const node of nodes) {
    if (!GROUPED_KIND_SET.has(node.kind)) {
      ungrouped.push(node);
      continue;
    }
    const bucket = byKind.get(node.kind);
    if (bucket) bucket.push(node);
    else byKind.set(node.kind, [node]);
  }
  const groups = GROUPED_KINDS.map((g) => ({
    kind: g.kind,
    nodes: byKind.get(g.kind) ?? [],
  })).filter((g) => g.nodes.length > 0);
  return { ungrouped, groups };
}

// Kinds whose rows never expand whatever a cached `hasChildren` says. `keyBrowser` adds
// `database`/`bucket` by capability, since `database` is expand-only elsewhere.
function isLeafKind(kind: NodeKind, keyBrowser = false): boolean {
  if (keyBrowser && (kind === 'database' || kind === 'bucket')) return true;
  return kind === 'view' || kind === 'matview' || kind === 'topic';
}

/**
 * A table expands only when the adapter says so (partitioned Postgres lists partitions);
 * view/matview/topic stay leaves.
 */
export function isLeafNode(
  node: Pick<TreeNode, 'kind' | 'hasChildren'>,
  keyBrowser = false,
): boolean {
  return node.kind === 'table' ? !node.hasChildren : isLeafKind(node.kind, keyBrowser);
}
