import { describe, expect, test } from 'bun:test';
import { linkGroups } from '../../frontend/src/ade/v2/links/linkGroups';
import type { Artifact, LinkCategory, Task } from '../../frontend/src/ade/v2/wire';
import { mkTask } from './support/adeV2Fixtures';

const CATEGORY_OF: Record<Artifact['kind'], LinkCategory> = {
  changeRequest: 'changeRequest',
  issue: 'issue',
  branch: 'branch',
  deployment: 'deployment',
  doc: 'docs',
  link: 'other',
};

// The backend files the category and face; the spec fills what a row of that kind would carry.
function art(over: Partial<Artifact> & Pick<Artifact, 'kind'>): Artifact {
  return {
    id: '',
    title: '',
    ref: '',
    url: '',
    status: '',
    repo: '',
    source: 'user',
    sessionId: '',
    createdAt: 0,
    category: CATEGORY_OF[over.kind],
    face: {
      host: 'h.test',
      hostKind: 'web',
      primary: over.title ?? '',
      mono: false,
      secondary: '',
    },
    ...over,
  };
}

type Sections = ReturnType<typeof linkGroups>;
const labels = (sections: Sections, id: string, tier: 'main' | 'related'): string[] =>
  sections.find((s) => s.id === id)?.[tier].map((i) => i.label) ?? [];

const jiraTask = (): Task =>
  mkTask({
    id: 'T',
    jira: {
      key: 'PAY-1',
      url: 'https://j.test/browse/PAY-1',
      face: { host: 'j.test', hostKind: 'web', primary: 'PAY-1', mono: true, secondary: '' },
    },
  });

const userCr = art({
  kind: 'changeRequest',
  id: 'u',
  title: 'user CR',
  url: 'https://h.test/pr/1',
});
const agentCr = art({
  kind: 'changeRequest',
  id: 'g',
  title: 'agent CR',
  url: 'https://h.test/pr/5',
  source: 'agent',
  createdAt: 5,
});

describe('linkGroups tiers', () => {
  test('A: a stored row matching ownUrls is main (trailing slash ignored), others are related', () => {
    const g = linkGroups(mkTask({ id: 'T' }), [userCr, agentCr], {
      ownUrls: ['https://h.test/pr/5/'],
    });
    expect(labels(g, 'changeRequest', 'main')).toEqual(['agent CR']);
    expect(labels(g, 'changeRequest', 'related')).toEqual(['user CR']);
  });

  test('B: without ownUrls every stored row is related, input order holds', () => {
    const g = linkGroups(mkTask({ id: 'T' }), [userCr, agentCr]);
    expect(labels(g, 'changeRequest', 'main')).toEqual([]);
    expect(labels(g, 'changeRequest', 'related')).toEqual(['user CR', 'agent CR']);
  });

  test('C: Jira slot leads the main tickets, a detected issue follows; own key row dropped', () => {
    const g = linkGroups(jiraTask(), [
      art({ kind: 'issue', id: 's', title: 'PAY-2', url: 'https://j.test/browse/PAY-2' }),
      art({
        kind: 'issue',
        ref: 'NEW-5',
        title: 'NEW-5',
        url: 'https://j.test/browse/NEW-5',
        createdAt: 10,
      }),
      art({ kind: 'issue', ref: 'PAY-1', title: 'PAY-1', url: 'https://j.test/other/PAY-1' }),
    ]);
    expect(labels(g, 'issue', 'main')).toEqual(['PAY-1', 'NEW-5']);
    expect(labels(g, 'issue', 'related')).toEqual(['PAY-2']);
  });

  test('D: detected branches and deployments are main in every mount; stored ones are related', () => {
    const g = linkGroups(mkTask({ id: 'T' }), [
      art({ kind: 'branch', title: 'feat/x', source: 'git' }),
      art({ kind: 'deployment', title: 'prod', source: 'git' }),
      art({ kind: 'doc', id: 'd', title: 'Doc' }),
    ]);
    expect(labels(g, 'branch', 'main')).toEqual(['feat/x']);
    expect(labels(g, 'deployment', 'main')).toEqual(['prod']);
    expect(labels(g, 'docs', 'main')).toEqual([]);
    expect(labels(g, 'docs', 'related')).toEqual(['Doc']);
  });

  test('E: sections follow the draw order and empty ones are dropped', () => {
    const g = linkGroups(mkTask({ id: 'T' }), [
      art({ kind: 'link', id: 'l', title: 'Other', category: 'other' }),
      art({ kind: 'doc', id: 'f', title: 'Figma', category: 'design' }),
      art({ kind: 'doc', id: 'c', title: 'Slack', category: 'chat' }),
      art({ kind: 'branch', title: 'feat/x', source: 'git' }),
    ]);
    expect(g.map((s) => s.id)).toEqual(['branch', 'chat', 'design', 'other']);
  });
});

describe('linkGroups host slot', () => {
  const task = mkTask({
    id: 'T',
    hostUrl: 'https://h.test/pr/9',
    hostLink: { kind: 'changeRequest', provider: 'forge', ref: 'repo!9' } as Task['hostLink'],
  });

  test('F: the slot borrows title, status and face from the artifact on its URL and shows once', () => {
    const detected = art({
      kind: 'changeRequest',
      title: 'Fix retry backoff',
      ref: '#9',
      status: 'merged',
      url: 'https://h.test/pr/9/',
      source: 'host',
      face: {
        host: 'h.test/acme/api',
        hostKind: 'code',
        primary: 'Fix retry backoff',
        mono: false,
        secondary: '#9',
      },
    });
    const g = linkGroups(task, [
      detected,
      art({ kind: 'changeRequest', title: 'det', url: 'https://h.test/pr/10', source: 'host' }),
    ]);
    const main = g.find((s) => s.id === 'changeRequest')?.main ?? [];
    expect(main.map((i) => i.label)).toEqual(['Fix retry backoff', 'det']);
    expect(main[0]?.origin).toBe('host');
    expect(main[0]?.status).toBe('merged');
    expect(main[0]?.face.secondary).toBe('#9');
  });

  test('G: before artifacts load the slot reads from the host link', () => {
    const g = linkGroups(task, []);
    const item = g.find((s) => s.id === 'changeRequest')?.main[0];
    expect(item?.label).toBe('repo!9');
    expect(item?.face.primary).toBe('repo!9');
  });
});

describe('linkGroups found', () => {
  const foundPr = art({
    kind: 'changeRequest',
    title: 'api!21',
    url: 'https://h.test/pr/21',
    source: 'notes',
    foundIn: [
      { handoverId: 'h1', state: 'note', fromStep: 'Work', toStep: '', fromTask: '', createdAt: 1 },
    ],
  });
  const foundDoc = art({ kind: 'doc', title: 'Spec', url: 'https://d.test/spec', source: 'notes' });

  test('H: found links are related in the section of their category, never main', () => {
    const g = linkGroups(mkTask({ id: 'T' }), [userCr, foundPr, foundDoc]);
    expect(labels(g, 'changeRequest', 'related')).toEqual(['user CR', 'api!21']);
    expect(labels(g, 'docs', 'related')).toEqual(['Spec']);
    expect(g.flatMap((s) => s.main)).toEqual([]);
    const item = g.find((x) => x.id === 'changeRequest')?.related[1];
    expect(item?.origin).toBe('found');
    expect(item?.foundIn?.[0]?.handoverId).toBe('h1');
  });

  test('I: a found link whose URL is a slot is not shown', () => {
    const task = mkTask({ id: 'T', hostUrl: 'https://h.test/pr/21' });
    const g = linkGroups(task, [foundPr]);
    expect(g.flatMap((s) => s.related)).toEqual([]);
  });
});
