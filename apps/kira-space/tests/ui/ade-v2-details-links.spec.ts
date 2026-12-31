import { clipboard, codicon, expect, test } from './fixtures';
import { openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { openCard, row, section } from './support/links';
import { stubClipboard } from './support/logSpecs';
import type { ControlSnapshot } from './support/types';

// Details links: the add popover files typed or pasted text; a row's card edits in place. Backend
// half: adeflow TestDetailsLinks.

interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  url: string;
  ref: string;
  status: string;
  repo: string;
  source: string;
  sessionId: string;
  createdAt: number;
  category: string;
  face: { host: string; hostKind: string; primary: string; mono: boolean; secondary: string };
}
interface LinkArgs {
  taskId: string;
  text: string;
}
interface EditArgs {
  taskId: string;
  slot: string;
  id: string;
  text: string;
  kind: string;
}

const DETECTED: ArtifactFx = {
  id: '',
  kind: 'changeRequest',
  title: 'api!7',
  url: 'https://forge.test/acme/api/-/merge_requests/7',
  ref: '',
  status: '',
  repo: '',
  source: 'git',
  sessionId: '',
  createdAt: 0,
  category: 'changeRequest',
  face: { host: 'forge.test', hostKind: 'web', primary: 'api!7', mono: true, secondary: '' },
};

const listed = (): ArtifactFx[] =>
  contract<{ artifacts: ArtifactFx[] }>('ade-details-links', 'AdeTaskService.Artifacts')
    .artifacts.map((a, i) => ({ ...a, id: a.source === 'user' ? `a_${i}` : '' }))
    .concat(DETECTED);
const stored = (title: string): ArtifactFx => {
  const a = listed().find((x) => x.title === title);
  if (!a) throw new Error(`contract has no ${title}`);
  return a;
};
const addArgs = contract<LinkArgs>('ade-details-links', 'args:AdeTaskService.AddLink');
const editArgs = contract<EditArgs>('ade-details-links', 'args:AdeTaskService.EditLink');

const base = (addLink: Partial<ControlSnapshot> = {}): ControlSnapshot[] => [
  { channel: IPC.adeTaskArtifacts, response: { artifacts: listed(), gaps: [] } },
  {
    channel: IPC.adeTaskAddLink,
    response: contract('ade-details-links', 'AdeTaskService.AddLink'),
    ...addLink,
  },
  {
    channel: IPC.adeTaskEditLink,
    response: contract('ade-details-links', 'AdeTaskService.EditLink'),
  },
];

const paste = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator(t('ade-links-paste'));
const openAdd = async (page: import('@workbench/testing/ui/driver/api').UiPage) => {
  await page.locator(t('ade-links-add')).click();
  await expect(paste(page)).toBeVisible();
};
/** Pastes `text` with the keyboard into whatever holds the focus. */
const pasteKeys = async (page: import('@workbench/testing/ui/driver/api').UiPage, text: string) => {
  await clipboard.write(page, text);
  await page.keyboard.press('ControlOrMeta+V');
};

test('contract: stored rows carry their kind', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const kinds = await Promise.all(
    (await page.locator(`${t('ade-links-row')}[data-origin="stored"]`).all()).map((e) =>
      e.getAttribute('data-kind'),
    ),
  );
  expect(kinds.sort()).toEqual(
    listed()
      .filter((a) => a.id)
      .map((a) => a.kind)
      .sort(),
  );
  await expect(row(page, 'feat/x')).toHaveAttribute('data-kind', 'branch');
  const card = await openCard(page, 'feat/x');
  await expect(card.locator(`${t('ade-links-card-kind-branch')}`)).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await page.keyboard.press('Escape');
  const detected = await openCard(page, 'api!7');
  await expect(detected.locator(t('ade-links-card-kind'))).toHaveCount(0);
});

test('the card copies the link and shows it copied', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const feat = stored('feat/x');
  const card = await openCard(page, 'feat/x');
  const written = await stubClipboard(page);
  const copy = card.locator(t('ade-links-card-copy'));
  await copy.click();
  await expect.poll(written).toEqual([feat.url]);
  await expect(copy.locator(`${codicon('check')}`)).toBeVisible();
});

const SECTION_ORDER = [
  'changeRequest',
  'issue',
  'branch',
  'deployment',
  'docs',
  'chat',
  'design',
  'other',
];
const sectionIds = async (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  Promise.all(
    (await page.locator(t('ade-links-section')).all()).map((e) =>
      e.getAttribute('data-category', { timeout: 500 }).catch(() => null),
    ),
  );

test('links file under their category sections in draw order', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await expect
    .poll(() => sectionIds(page))
    .toEqual(
      SECTION_ORDER.filter((id) => id === 'issue' || listed().some((a) => a.category === id)),
    );
  await expect(
    section(page, 'issue').locator(t('ade-links-row'), { hasText: 'PAY-130' }),
  ).toHaveCount(1);
  for (const a of listed()) {
    const found = section(page, a.category).locator(t('ade-links-row'), {
      hasText: a.face.primary,
    });
    expect(await found.count(), a.title).toBeGreaterThan(0);
  }
  const jira = await openCard(page, 'PAY-130');
  await expect(jira.locator(t('ade-links-card-url'))).toHaveCount(1);
});

test('a section without links is not drawn', async ({ relaunch }) => {
  const docsAndOther = listed().filter(
    (a) => a.id && (a.category === 'docs' || a.category === 'other'),
  );
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: docsAndOther, gaps: [] } },
  ]);
  await openTask(page, 'T_alerts');
  await expect.poll(() => sectionIds(page)).toEqual(['issue', 'docs', 'other']);
  await expect(page.locator(t('ade-links-empty'))).toHaveCount(0);
});

test('pasting into the add popover files at once', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).focus();
  await pasteKeys(page, 'https://wiki.example/pasted');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({
    taskId: 'T_alerts',
    text: 'https://wiki.example/pasted',
  });
});

test('pasting on a focused row files at once', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await row(page, 'feat/x').focus();
  await pasteKeys(page, 'https://wiki.example/strip');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({
    taskId: 'T_alerts',
    text: 'https://wiki.example/strip',
  });
});

test('a title typed before a pasted link stays; Enter sends both', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('Design notes ');
  await paste(page).pressSequentially('https://docs.google.com/document/d/abc/edit');
  expect(calls(control, IPC.adeTaskAddLink)).toHaveLength(0);
  await expect(paste(page)).toHaveValue(addArgs.text);
  await paste(page).press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({ ...addArgs, taskId: 'T_alerts' });
});

test('Escape closes the add popover without a call; reopening shows the line', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('half a thought');
  await paste(page).press('Escape');
  await expect(page.locator(t('ade-links-add-popover'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskAddLink)).toHaveLength(0);
  await openAdd(page);
  await expect(paste(page)).toHaveValue('half a thought');
  await paste(page).press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  await expect(paste(page)).toHaveValue('');
  await paste(page).press('Escape');
  await openAdd(page);
  await expect(paste(page)).toHaveValue('');
});

test('a press outside the links closes the add popover; reopening shows the line', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('half a thought');
  await page.locator(t('titlebar-app-title')).click();
  await expect(page.locator(t('ade-links-add-popover'))).toHaveCount(0);
  await openAdd(page);
  await expect(paste(page)).toHaveValue('half a thought');
  await page.locator(t('ade-links-add')).click();
  await expect(page.locator(t('ade-links-add-popover'))).toHaveCount(0);
});

test('the line waits for its task through another task and a hidden side', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('half a thought');
  await paste(page).press('Escape');
  await openTask(page, 'T_bill');
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await expect(paste(page)).toHaveValue('half a thought');
  await page.keyboard.press('ControlOrMeta+Alt+b');
  await expect(page.locator(t('ade-links-add-popover'))).toHaveCount(0);
  await page.keyboard.press('ControlOrMeta+Alt+b');
  await openAdd(page);
  await expect(paste(page)).toHaveValue('half a thought');
});

test('the side chord asks before it drops a changed link card', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const card = await openCard(page, 'Runbook');
  await card.locator(t('ade-links-card-edit')).click();
  const input = page.locator(t('ade-links-edit-input'));
  await input.fill('Rollback steps');
  await page.keyboard.press('ControlOrMeta+Alt+b');
  const ask = page.locator(t('confirm-dialog'));
  await ask.locator(t('confirm-dialog-close')).click();
  await expect(input).toHaveValue('Rollback steps');
  await page.keyboard.press('ControlOrMeta+Alt+b');
  await ask.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  await expect(page.locator(t('ade-task-side'))).toHaveCount(0);
});

test('a changed link card asks on an outside press and Cancel keeps the text', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const card = await openCard(page, 'Runbook');
  await card.locator(t('ade-links-card-edit')).click();
  const input = page.locator(t('ade-links-edit-input'));
  await input.fill('Rollback steps');
  await page.locator(t('titlebar-app-title')).click();
  const ask = page.locator(t('confirm-dialog'));
  await expect(ask).toBeVisible();
  await ask.locator(t('confirm-dialog-close')).click();
  await expect(ask).toHaveCount(0);
  await expect(input).toHaveValue('Rollback steps');
  expect(calls(control, IPC.adeTaskEditLink)).toHaveLength(0);
  await page.locator(t('titlebar-app-title')).click();
  await ask.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskEditLink)).toHaveLength(0);
});

test('a refused line shows the error and keeps the text', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    relaunch,
    base({
      response: undefined,
      error: { code: 'E_BAD_REQUEST', message: 'Not a link or issue key.' },
    }),
  );
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('just some words');
  await paste(page).press('Enter');
  await expect(page.locator(t('ade-links-paste-error'))).toContainText('Not a link');
  await expect(paste(page)).toHaveValue('just some words');
});

test('an already-shown link answers with a quiet note', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    relaunch,
    base({ response: { filed: 'known', kind: 'issue', artifact: null } }),
  );
  await openTask(page, 'T_alerts');
  await openAdd(page);
  await paste(page).fill('PAY-130');
  await paste(page).press('Enter');
  await expect(page.locator(t('ade-links-paste-known'))).toBeVisible();
  await expect(paste(page)).toHaveValue('');
});

test('contract: editing a stored link sends its text as typed; Escape cancels; F2 opens', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const runbook = stored('Runbook');

  const card = await openCard(page, 'Runbook');
  await card.locator(t('ade-links-card-edit')).click();
  const input = page.locator(t('ade-links-edit-input'));
  await expect(input).toHaveValue(`${runbook.title} ${runbook.url}`);
  await input.fill(editArgs.text);
  await input.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskEditLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskEditLink)[0]?.args).toEqual({
    ...editArgs,
    taskId: 'T_alerts',
    id: runbook.id,
  });

  await row(page, 'Runbook').focus();
  await page.keyboard.press('F2');
  await expect(input).toBeVisible();
  await input.fill('discarded');
  await input.press('Escape');
  await expect(input).toHaveCount(0);
  expect(calls(control, IPC.adeTaskEditLink)).toHaveLength(1);
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);

  const again = await openCard(page, 'Runbook');
  await again.locator(t('ade-links-card-edit')).click();
  await input.fill('');
  await input.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskRemoveArtifact)).toHaveLength(1);
});

test('the card re-files a stored link; detected links have no kind picker or edit', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const link = stored('wiki.example/x');
  const card = await openCard(page, 'https://wiki.example/x');
  await card.locator(t('ade-links-card-kind-doc')).click();
  await expect.poll(() => calls(control, IPC.adeTaskEditLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskEditLink)[0]?.args).toEqual({
    taskId: 'T_alerts',
    slot: 'stored',
    id: link.id,
    text: '',
    kind: 'doc',
  });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  await expect(row(page, 'api!7')).toHaveAttribute('data-origin', 'detected');
  const detected = await openCard(page, 'api!7');
  await expect(detected.locator(t('ade-links-card-kind'))).toHaveCount(0);
  await expect(detected.locator(t('ade-links-card-edit'))).toHaveCount(0);
});

test('removing the Jira link clears the slot', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const card = await openCard(page, 'PAY-130');
  await card.locator(t('ade-links-card-remove')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { clearJira: true },
  });
});
