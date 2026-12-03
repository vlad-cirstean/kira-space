import { computed, watch } from 'vue';
import { useOpsStore } from '../../../state/ops';
import type { SpaceOpRecord } from '../../../state/opsDomain';
import { type AdeOpKind, useAdeOpsStore } from './adeOps';

// The one mapping from backend kinds (agent ops, remote-touching `mcp` git tools) to client kinds;
// a new op is one row.
const AGENT_KINDS: Record<string, AdeOpKind> = {
  agentApproval: 'agentApproval',
  agentWorktreeRemove: 'agentWorktreeRemove',
  agentReconcile: 'agentReconcile',
};
const MCP_KINDS: Record<string, AdeOpKind> = {
  'remote.fetch': 'agentFetch',
  'branch.push': 'agentPush',
};

function mirrorKind(rec: SpaceOpRecord): AdeOpKind | null {
  if (!rec.taskId) return null;
  if (rec.category === 'agent') return AGENT_KINDS[rec.kind] ?? null;
  if (rec.category === 'mcp' && rec.module === 'ade') return MCP_KINDS[rec.kind] ?? null;
  return null;
}

/** Mirrors running backend agent ops into `adeOps`; ops finished at hydration never track, so a
 * restart replays no toast. */
export function installAdeOpMirror(): () => void {
  const log = useOpsStore();
  const ops = useAdeOpsStore();
  const tracked = new Set<string>();
  const mirrored = computed(() => log.records.filter((r) => mirrorKind(r) !== null));
  return watch(
    mirrored,
    (records) => {
      const live = new Set<string>();
      for (const rec of records) {
        const kind = mirrorKind(rec);
        const id = `be:${rec.id}`;
        if (!kind) continue;
        live.add(id);
        if (rec.status === 'running') {
          if (tracked.has(id)) continue;
          tracked.add(id);
          ops.track({ id, kind, taskId: rec.taskId });
        } else if (tracked.delete(id)) {
          ops.settle(id, {
            ok: rec.status === 'ok',
            error: rec.error ?? undefined,
            durationMs: rec.durationMs ?? 0,
          });
        }
      }
      // A cleared log drops a running op's record: end its chip without a toast.
      for (const id of tracked) {
        if (live.has(id)) continue;
        tracked.delete(id);
        ops.settle(id, { ok: true, durationMs: 0 });
      }
    },
    { immediate: true },
  );
}
