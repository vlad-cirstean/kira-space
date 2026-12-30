import { defaultLayout } from '@shared/domain/layout';
import { expect, test } from '../../ui/fixtures';
import { openLaunchMenu } from '../../ui/support/adeV2';
import { IPC } from '../../ui/support/ipcChannels';
import { STORY, STORY_LAUNCH, storyBoard } from '../support/buildStory';
import { shoot } from '../support/shoot';

const t = (id: string) => `[data-testid="${id}"]`;

const sideClosed = {
  channel: IPC.layoutGetAll,
  response: {
    ...defaultLayout,
    panel: { ...defaultLayout.panel, ade: { ...defaultLayout.panel.ade, sideOpen: false } },
  },
};

test('build start task: board and new task', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({ ...STORY_LAUNCH, control: storyBoard() });
  await win.locator(t('ade-plan')).waitFor();
  await expect(win.locator(`${t('ade-task')}[data-task-id="${STORY.taskId}"]`)).toContainText(
    STORY.taskTitle,
  );
  await shoot(win, 'build-start-board', consoleErrors);

  await win.locator(t('ade-add')).click();
  await win.locator(t('ade-nw-title')).fill(STORY.taskTitle);
  await win.locator(t('ade-nw-link')).fill('PAY-102');
  await expect(win.locator(t('ade-add-popover'))).toBeVisible();
  await shoot(win, 'build-start-capture', consoleErrors);
});

test('build start task: workflow and step', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({ ...STORY_LAUNCH, control: storyBoard() });
  await win.locator(t('ade-plan')).waitFor();
  await win.locator(t('ade-tab-workflows')).click();
  await win.locator(t('ade-workflows')).waitFor();
  await expect(win.locator(t('ade-wf-md'))).toBeVisible();
  await expect(win.locator(t('ade-wf-row-name')).first()).toHaveText(STORY.workflowName);
  await shoot(win, 'build-start-workflow', consoleErrors);
});

test('build start task: launch menu', async ({ relaunch, consoleErrors }) => {
  // The launch is about the sessions: the side panel stays out of the picture.
  const { window: win } = await relaunch({
    ...STORY_LAUNCH,
    control: storyBoard([sideClosed]),
  });
  await win.locator(t('ade-plan')).waitFor();
  await win
    .locator(`${t('ade-card')}[data-task-id="${STORY.taskId}"] ${t('ade-card-head')}`)
    .click();
  await openLaunchMenu(win);
  await expect(win.locator(t('context-menu'))).toBeInViewport();
  await shoot(win, 'build-start-launch', consoleErrors);
});
