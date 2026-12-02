import type { ApiFileVariable } from '@shared/domain/apiConfig';
import type { FieldSpec } from '@workbench/config/configForm';

// Every leaf the variables dialog writes, in the file's own keys. A collection file shares the table:
// its name and description never change in the dialog, so they produce no edit. The variable list is
// written whole; keys not listed (a collection's items) are never sent.
export const FILE_FIELDS: readonly FieldSpec[] = [
  { path: ['name'] },
  { path: ['description'], unsetWhenEmpty: true },
  { path: ['color'], unsetWhenEmpty: true, unsetWhen: 'none' },
  { path: ['agentAutoApproveReads'], unsetWhen: false },
  { path: ['agentReview'], presence: true },
  { path: ['agentReview', 'read'], unsetWhen: 'inherit' },
  { path: ['agentReview', 'write'], unsetWhen: 'inherit' },
  { path: ['variables'], unsetWhenEmpty: true },
];

export type VariablesSection = 'environment' | 'agent' | 'yaml';

/** Pointers each section claims, for the problem strip. */
export const VARIABLES_SECTION_POINTERS = {
  environment: ['/name', '/description', '/color'],
  agent: ['/agentAutoApproveReads', '/agentReview'],
} as const satisfies Record<Exclude<VariablesSection, 'yaml'>, readonly string[]>;

/** A row as the file holds it: empty keys dropped, and a secret never keeps a plain value. */
export function cleanVariable(v: ApiFileVariable): ApiFileVariable {
  const out: ApiFileVariable = { name: v.name };
  if (v.secret) out.secret = v.secret;
  else if (v.value) out.value = v.value;
  if (v.description) out.description = v.description;
  if (v.agent) {
    out.agent = true;
    if (v.secret && v.agentHosts?.length) out.agentHosts = v.agentHosts;
  }
  return out;
}

const HOST_VARIABLES = new Set(['base_url', 'baseUrl', 'baseURL', 'api_url', 'host', 'url']);
const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);

/** The host a secret shared with agents most likely belongs to: the first base-URL-like variable that
 *  parses as an http(s) URL. Plain http to a non-loopback host needs its `http://` prefix. */
export function defaultAgentHosts(variables: readonly ApiFileVariable[]): string[] {
  for (const v of variables) {
    if (!HOST_VARIABLES.has(v.name) || !v.value) continue;
    try {
      const u = new URL(v.value);
      if (u.protocol !== 'https:' && u.protocol !== 'http:') continue;
      const plain = u.protocol === 'http:' && !LOOPBACK.has(u.hostname);
      return [plain ? `http://${u.host}` : u.host];
    } catch {
      // Not a URL: try the next variable.
    }
  }
  return [];
}
