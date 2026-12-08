import type { ScriptRunRestoreItem, ScriptRunStarted } from '@shared/domain/scriptRuns';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import type { RestoreRow } from '@workbench/restore/types';
import { useAutomationsModule } from '../module';
import { useScriptTabs } from '../scriptTabs';

function badges(it: ScriptRunRestoreItem): string[] {
  const out: string[] = [];
  if (it.kind === 'smart') out.push(t('common.smartScript.label'));
  if (it.model) out.push(it.model);
  if (it.trigger === 'scheduled') out.push(t('automations.run.triggerScheduled.label'));
  if (it.trigger === 'mcp') out.push(t('automations.run.triggerMcp.label'));
  if (it.taskTitle)
    out.push(
      it.branchLabel
        ? t('automations.run.taskOnBranch.label', { task: it.taskTitle, branch: it.branchLabel })
        : t('automations.run.taskOnly.label', { task: it.taskTitle }),
    );
  if (it.resume) out.push(t('automations.restore.resume.label'));
  if (it.params.length > 0)
    out.push(t('automations.restore.params.label', { count: it.params.length }));
  return out;
}

/** Dialog rows for runs a restart cut; `errors` maps run id to last restore failure. */
export function runRestoreRows(
  items: readonly ScriptRunRestoreItem[],
  errors: ReadonlyMap<string, string>,
  group?: string,
): RestoreRow[] {
  return items.map((it) => ({
    id: it.runId,
    label: it.scriptName,
    detail: it.command,
    folder: it.cwd,
    badges: badges(it),
    state: it.status === 'ready' ? 'ready' : 'unavailable',
    status: it.status,
    reason: it.status === 'ready' ? undefined : it.reason,
    error: errors.get(it.runId),
    group,
  }));
}

/** Opens each started run's tab the way the run dialog does, one after another; returns the open
 * failures by run id. */
export function useOpenRestoredRuns(): (
  items: readonly ScriptRunRestoreItem[],
  outcomes: readonly { runId: string; started: ScriptRunStarted | null }[],
) => Promise<Map<string, string>> {
  const ctx = useAutomationsModule();
  const tabs = useScriptTabs();
  async function open(it: ScriptRunRestoreItem, started: ScriptRunStarted): Promise<void> {
    const key = { scriptId: it.scriptId, taskId: it.taskId, branchId: it.branchId };
    if (!started.terminal) {
      tabs.openRun({ ...key, runId: started.runId, label: it.scriptName });
      return;
    }
    await ctx.openTerminalTab({
      cwd: started.terminal.cwd,
      launch: {
        command: it.command,
        label: it.scriptName,
        color: it.color,
        kind: 'script',
        scriptId: it.scriptId,
        launchToken: started.terminal.token,
        taskId: it.taskId,
        branchId: it.branchId,
      },
      replace: tabs.replaceTarget(key),
    });
  }
  return async (items, outcomes) => {
    const errors = new Map<string, string>();
    for (const o of outcomes) {
      const it = items.find((i) => i.runId === o.runId);
      if (!it || !o.started) continue;
      try {
        await open(it, o.started);
      } catch (err) {
        errors.set(o.runId, errorText(err));
      }
    }
    return errors;
  };
}
