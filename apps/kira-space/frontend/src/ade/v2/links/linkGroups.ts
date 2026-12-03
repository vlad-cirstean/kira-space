import type { MessageKey } from '@theme/i18n/types';
import { artifactStatusTone } from '../artifacts/status';
import type { Tone } from '../board/actions';
import type { Artifact, ArtifactFound, LinkCategory, LinkFace, Task } from '../wire';

export interface LinkItem {
  key: string;
  /** Title, else its ref; never a bare number. */
  label: string;
  title: string;
  repo: string;
  /** Who reported it: `jira`, `host`, `git`, `agent`, `user`, `task`, `notes`. */
  source: string;
  editText: string;
  url: string;
  kind: Artifact['kind'];
  /** `jira`/`host` are the task's own fields; `found` links come from notes, never main. */
  origin: 'jira' | 'host' | 'stored' | 'detected' | 'found';
  foundIn?: ArtifactFound[];
  artifactId?: string;
  /** Reporting Kira session; '' = user, detected or unknown. */
  sessionId: string;
  status?: string;
  tone?: Tone;
  /** Row text (host line, primary); computed by the backend. */
  face: LinkFace;
  category: LinkCategory;
  /** `main`: the task's own (slots, detected, own change requests); the rest are related. */
  tier: 'main' | 'related';
}

const norm = (url: string): string => url.trim().replace(/\/+$/, '');
const BARE_REF = /^[#!]\d+$/;

function artifactLabel(a: Artifact): string {
  if (a.title) return a.title;
  if (a.ref) return BARE_REF.test(a.ref) && a.repo ? `${a.repo}${a.ref}` : a.ref;
  return a.url;
}

/** Free text a stored row edits as: `title url`, bare url, or title/ref. */
function storedEditText(a: Artifact): string {
  if (!a.url) return a.title || a.ref;
  return a.title && a.title !== a.url ? `${a.title} ${a.url}` : a.url;
}

function fromArtifact(a: Artifact, tier: LinkItem['tier']): LinkItem {
  const stored = a.id !== '';
  const found = a.source === 'notes';
  const detectedKey = `detected:${a.kind}:${a.url}:${a.ref}:${a.title}:${a.repo}`;
  return {
    key: stored ? `stored:${a.id}` : found ? `found:${a.url}` : detectedKey,
    label: artifactLabel(a),
    title: a.title || artifactLabel(a),
    repo: a.repo,
    source: a.source,
    editText: stored ? storedEditText(a) : a.title,
    url: a.url,
    kind: a.kind,
    origin: stored ? 'stored' : found ? 'found' : 'detected',
    foundIn: found ? (a.foundIn ?? []) : undefined,
    artifactId: stored ? a.id : undefined,
    sessionId: a.sessionId,
    status: a.status || undefined,
    tone: a.status ? artifactStatusTone(a.status) : undefined,
    face: a.face,
    category: a.category,
    tier,
  };
}

export type { LinkCategory };

const CATEGORY_ORDER: readonly LinkCategory[] = [
  'changeRequest',
  'issue',
  'branch',
  'deployment',
  'docs',
  'chat',
  'design',
  'other',
];

export const CATEGORY_LABEL = {
  changeRequest: 'space.ade.links.category.changeRequest.label',
  issue: 'space.ade.links.category.issue.label',
  branch: 'common.module.branches.label',
  deployment: 'space.ade.links.category.deployment.label',
  docs: 'space.ade.links.category.docs.label',
  chat: 'space.ade.links.category.chat.label',
  design: 'space.ade.links.category.design.label',
  other: 'space.ade.links.category.other.label',
} as const satisfies Record<LinkCategory, MessageKey>;

export const CATEGORY_ICON = {
  changeRequest: 'git-pull-request',
  issue: 'issues',
  branch: 'git-branch',
  deployment: 'rocket',
  docs: 'book',
  chat: 'comment-discussion',
  design: 'symbol-color',
  other: 'link',
} as const satisfies Record<LinkCategory, string>;

export const KINDS: readonly Artifact['kind'][] = [
  'issue',
  'changeRequest',
  'branch',
  'deployment',
  'doc',
  'link',
];

export interface LinkSection {
  id: LinkCategory;
  main: LinkItem[];
  related: LinkItem[];
}

/** Main: slots, detected rows and stored rows whose URL is in `ownUrls`; related: the rest. */
function tierOf(a: Artifact, ownSet: ReadonlySet<string>): LinkItem['tier'] {
  if (a.source === 'notes') return 'related';
  if (a.id === '') return 'main';
  return a.url !== '' && ownSet.has(norm(a.url)) ? 'main' : 'related';
}

/** Host-link slot: borrows face, category, title, status from the artifact on its URL, else
 * `task.hostLink`. */
function hostSlot(task: Task, match: Artifact | undefined): LinkItem {
  const url = task.hostUrl;
  const ref = task.hostLink?.ref || '';
  if (match) {
    return {
      ...fromArtifact(match, 'main'),
      key: 'host',
      kind: task.hostLink?.kind ?? match.kind,
      editText: url,
      origin: 'host',
      source: 'host',
      sessionId: '',
      artifactId: undefined,
      foundIn: undefined,
    };
  }
  const kind = task.hostLink?.kind ?? 'link';
  return {
    key: 'host',
    label: ref || url,
    title: ref || url,
    repo: '',
    source: 'host',
    editText: url,
    url,
    kind,
    origin: 'host',
    sessionId: '',
    face: { host: '', hostKind: '', primary: ref || url, mono: ref !== '', secondary: '' },
    category: kind === 'changeRequest' ? 'changeRequest' : kind === 'issue' ? 'issue' : 'other',
    tier: 'main',
  };
}

/** The task's links as sections in draw order: main first, slots leading, then related. */
export function linkGroups(
  task: Task,
  artifacts: readonly Artifact[],
  opts: { ownUrls?: readonly string[] } = {},
): LinkSection[] {
  const main: LinkItem[] = [];
  const jira = task.jira;
  if (jira) {
    main.push({
      key: 'jira',
      label: jira.key,
      title: jira.key,
      repo: '',
      source: 'jira',
      editText: jira.url || jira.key,
      url: jira.url,
      kind: 'issue',
      origin: 'jira',
      sessionId: '',
      face: jira.face,
      category: 'issue',
      tier: 'main',
    });
  }
  if (task.hostUrl) {
    const target = norm(task.hostUrl);
    main.push(
      hostSlot(
        task,
        artifacts.find((a) => a.url !== '' && norm(a.url) === target),
      ),
    );
  }
  const seen = new Set(main.map((m) => norm(m.url)).filter(Boolean));
  const ownSet = new Set((opts.ownUrls ?? []).map(norm).filter(Boolean));
  const rest: LinkItem[] = [];
  for (const a of artifacts) {
    if (a.url && seen.has(norm(a.url))) continue;
    // A detected row for the Jira key the task already shows.
    if (a.kind === 'issue' && jira && (a.title === jira.key || a.ref === jira.key)) continue;
    if (a.url) seen.add(norm(a.url));
    const item = fromArtifact(a, tierOf(a, ownSet));
    (item.tier === 'main' ? main : rest).push(item);
  }
  const all = [...main, ...rest];
  return CATEGORY_ORDER.map((id) => {
    const inSection = all.filter((item) => item.category === id);
    return {
      id,
      main: inSection.filter((i) => i.tier === 'main'),
      related: inSection.filter((i) => i.tier === 'related'),
    };
  }).filter((s) => s.main.length + s.related.length > 0);
}
