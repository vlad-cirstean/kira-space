import { IS_MAC } from '@theme/shortcutText';
import type { ExecTool } from '../../../state/execToolsDomain';
import type { ExecAction, ExecLevels, ExecRule } from '../../../state/settingsDomain';

const LABEL = '[a-z0-9]([a-z0-9-]*[a-z0-9])?';
const NAME = `${LABEL}(\\.${LABEL})*`;
const HOST = new RegExp(`^(\\*\\.)?${NAME}(:\\d{1,5})?$|^\\[[0-9a-f:.]+\\](:\\d{1,5})?$`, 'i');
const TARGET_NAME = /^[A-Za-z0-9@._:/*-]+$/;

/**
 * Shape check for one host entry: `*`, `host`, `host:port`, `*.domain` or a bracketed IPv6 literal. Go
 * stays authoritative (it also normalizes IDN hosts); this only catches obvious typos before Save.
 */
export function isHostPattern(entry: string): boolean {
  if (entry === '*') return true;
  if (!HOST.test(entry)) return false;
  const port = /:(\d+)$/.exec(entry);
  return !port || (Number(port[1]) >= 1 && Number(port[1]) <= 65535);
}

/** Shape check for one name entry (a kubectl context): letters, digits and `@._:/-`, `*` as wildcard. */
export function isNamePattern(entry: string): boolean {
  return TARGET_NAME.test(entry);
}

export function isTargetPattern(tool: ExecTool, entry: string): boolean {
  return tool.target === 'host' ? isHostPattern(entry) : isNamePattern(entry);
}

/** The levels in force for a tool: the stored ones, else the tool's built-in defaults. */
export function effectiveLevels(tool: ExecTool, stored: Record<string, ExecLevels>): ExecLevels {
  return stored[tool.binary] ?? (tool.defaults as ExecLevels);
}

/** True when an allow rule matches any target, so its commands all skip approval. */
export function allowsAnyTarget(rules: readonly ExecRule[]): boolean {
  return rules.some((r) => r.action === 'allow' && r.targets.includes('*'));
}

/** True when every effect is denied by default and no allow rule exists, so every command is refused. */
export function deniesEverything(
  tool: ExecTool,
  rules: readonly ExecRule[],
  stored: Record<string, ExecLevels>,
): boolean {
  const levels = effectiveLevels(tool, stored);
  const denied = tool.effects.every((e) => levels[e as keyof ExecLevels] === 'deny');
  return denied && !rules.some((r) => r.action === 'allow');
}

export function actionLabelKey(a: ExecAction) {
  if (a === 'allow') return 'studio.project.connectionDialog.mcp.allow.label' as const;
  if (a === 'ask') return 'studio.project.connectionDialog.mcp.prompt.label' as const;
  return 'common.action.deny.label' as const;
}

export type OS = 'darwin' | 'linux' | 'windows';

/** The OS the app runs on, to pick which install steps to show. */
export function runningOS(): OS {
  if (IS_MAC) return 'darwin';
  return navigator.userAgent.includes('Windows') ? 'windows' : 'linux';
}
