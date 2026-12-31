import {
  codeEditorText,
  expectHighlighted,
  replaceCodeEditorText,
} from '@workbench/testing/ui/codeEditor';
import { settle } from '@workbench/testing/ui/driver/ops';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openHttpMode } from './support/apiMode';

const KEY = 'api-variables-form';
const ENV_FILE = 'staging.environment.yaml';

interface FileFx {
  file: string;
  hash: string;
  text: string;
  kind: string;
}
interface FormFx {
  text: string;
  problem: { line: number; message: string } | null;
}

const file = (key: string) => contract<FileFx>(KEY, `file#${key}`);
const form = (name: string) => contract<FormFx>(KEY, `form#${name}`);
const formCall = (name: string): ControlSnapshot => ({
  channel: IPC.apiConfigForm,
  args: contract(KEY, `args:ApiConfigService.Form#${name}`),
  response: form(name),
});

const NOW = '2026-01-01T00:00:00Z';
const COLLECTIONS = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders API',
      file: file('collection').file,
      sortOrder: 0,
      createdAt: NOW,
      updatedAt: NOW,
      environment: '',
    },
  ],
  items: [],
};
const ENVIRONMENTS = [
  {
    id: 'env-staging',
    name: 'Staging',
    sortOrder: 0,
    isActive: false,
    color: 'green',
    description: '',
    file: ENV_FILE,
  },
];

const dlg = '[data-testid="api-variables-dialog"]';

async function launchEnvironment(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
  extra: ControlSnapshot[] = [],
  fileKey = 'read',
) {
  const app = await relaunch({
    control: [
      { channel: IPC.collectionsList, response: COLLECTIONS },
      { channel: IPC.variablesListEnvironments, response: ENVIRONMENTS },
      { channel: IPC.apiConfigFile, args: { file: ENV_FILE }, response: file(fileKey) },
      formCall('read'),
      ...extra,
    ],
  });
  await openHttpMode(app.window);
  await app.window.click('[data-testid="api-environments"]');
  await app.window.click('[data-testid="matrix-col-menu-env-staging"]');
  await app.window.click('[data-testid="menu-item-rename"]');
  await expect(app.window.locator(dlg)).toBeVisible();
  return app;
}

async function openEnvironment(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
  extra: ControlSnapshot[] = [],
) {
  const app = await launchEnvironment(relaunch, extra);
  await expect(app.window.locator('[data-testid="api-environment-name"]')).toHaveValue('Staging');
  return app;
}

test('contract: a form edit lands in the YAML tab with its comments', async ({ relaunch }) => {
  const { window: page } = await openEnvironment(relaunch, [formCall('rename')]);
  await page.locator('[data-testid="api-environment-name"]').fill('Staging EU');
  await settle(page, 'the form sends its edit once typing pauses', 300);
  await page.locator('[data-testid="api-tab-yaml"]').click();
  const editor = page.locator('[data-testid="api-variables-text"]');
  await expect.poll(() => codeEditorText(editor)).toBe(form('rename').text);
  expect(form('rename').text).toContain('# Staging servers for the web team.');
  expect(form('rename').text).toContain('# shown in the picker');
  await expectHighlighted(editor, 'yaml');
});

test('contract: a non-UTF-8 file opens read-only', async ({ relaunch }) => {
  const { window: page } = await launchEnvironment(relaunch, [], 'nonUtf8');
  await expect(page.locator('[data-testid="api-variables-read-only"]')).toBeVisible();
  await expect(page.locator(`${dlg} [data-testid="config-file-problem"]`)).toBeVisible();
  await expect(page.locator('[data-testid="api-tab-environment"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="api-variables-text"]')).toHaveCount(0);
});

test('a valid config shows no notice on any tab', async ({ relaunch }) => {
  const { window: page } = await openEnvironment(relaunch);
  await expect(page.locator(`${dlg} [data-testid="config-file-problem"]`)).toHaveCount(0);
  await page.locator('[data-testid="api-tab-agent"]').click();
  await expect(page.locator(`${dlg} [data-testid="config-file-problem"]`)).toHaveCount(0);
  await page.locator('[data-testid="api-tab-yaml"]').click();
  await expect(page.locator(`${dlg} [data-testid="config-file-problem"]`)).toHaveCount(0);
});

test('contract: a YAML edit shows in the form', async ({ relaunch }) => {
  const { window: page } = await openEnvironment(relaunch, [formCall('yaml')]);
  await page.locator('[data-testid="api-tab-yaml"]').click();
  await replaceCodeEditorText(
    page,
    page.locator('[data-testid="api-variables-text"]'),
    form('yaml').text,
  );
  await page.locator('[data-testid="api-tab-environment"]').click();
  await expect(page.locator('[data-testid="api-environment-name"]')).toHaveValue('Staging yaml');
});

test('contract: bad YAML disables the form and names the line', async ({ relaunch }) => {
  const { window: page } = await openEnvironment(relaunch, [formCall('bad')]);
  await page.locator('[data-testid="api-tab-yaml"]').click();
  await replaceCodeEditorText(
    page,
    page.locator('[data-testid="api-variables-text"]'),
    form('bad').text,
  );
  await settle(page, 'the text is decoded once typing pauses', 600);
  await page.locator('[data-testid="api-tab-environment"]').click();
  await expect(page.locator('[data-testid="api-variables-problem"]')).toContainText(
    `Line ${form('bad').problem?.line}`,
  );
  await expect(page.locator('[data-testid="api-variables-save"]')).toBeDisabled();
});

test('contract: Save sends the edited text and the loaded hash', async ({ relaunch }) => {
  const { window: page, control } = await openEnvironment(relaunch, [
    formCall('rename'),
    { channel: IPC.apiConfigSaveFile, response: file('saved') },
    // The saved answer becomes the draft, whose text is decoded again.
    {
      channel: IPC.apiConfigForm,
      args: { file: ENV_FILE, text: file('saved').text, edits: [] },
      response: form('read'),
    },
  ]);
  await page.locator('[data-testid="api-environment-name"]').fill('Staging EU');
  await settle(page, 'the form sends its edit once typing pauses', 300);
  await page.locator('[data-testid="api-variables-save"]').click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.apiConfigSaveFile)?.args)
    .toEqual({ file: ENV_FILE, text: form('rename').text, baseHash: file('read').hash });
});

test('a save over a file changed elsewhere offers Reload and Overwrite', async ({ relaunch }) => {
  const { window: page } = await openEnvironment(relaunch, [
    formCall('rename'),
    {
      channel: IPC.apiConfigSaveFile,
      error: {
        code: 'E_CONFLICT',
        message: 'This file changed on disk since you started editing.',
      },
    },
  ]);
  await page.locator('[data-testid="api-environment-name"]').fill('Staging EU');
  await settle(page, 'the form sends its edit once typing pauses', 300);
  await page.locator('[data-testid="api-variables-save"]').click();
  await expect(page.locator(`${dlg} [data-testid="api-variables-reload"]`)).toBeVisible();
  await expect(page.locator(`${dlg} [data-testid="api-variables-overwrite"]`)).toBeVisible();
});

test('a collection file opens on YAML from the default column menu', async ({ relaunch }) => {
  const { window: page } = await (async () => {
    const app = await relaunch({
      control: [
        { channel: IPC.collectionsList, response: COLLECTIONS },
        { channel: IPC.variablesListEnvironments, response: [] },
        {
          channel: IPC.variablesList,
          args: { scope: 'collection', ownerId: 'col-1' },
          response: [
            {
              id: 'var-1',
              scope: 'collection',
              ownerId: 'col-1',
              name: 'host',
              value: 'api.example.com',
              isSecret: false,
              secretSet: false,
              sortOrder: 0,
              description: '',
            },
          ],
        },
        {
          channel: IPC.apiConfigFile,
          args: { file: file('collection').file },
          response: file('collection'),
        },
        {
          channel: IPC.apiConfigForm,
          args: { file: file('collection').file, text: file('collection').text, edits: [] },
          response: { text: file('collection').text, value: { name: 'Orders API' }, problem: null },
        },
      ],
    });
    await openHttpMode(app.window);
    await app.window.click('[data-testid="api-environments"]');
    await app.window.click('[data-testid="matrix-col-menu-col-1"]');
    await expect(app.window.locator('[data-testid="menu-item-dotenv"]')).toHaveCount(0);
    await app.window.click('[data-testid="menu-item-yaml"]');
    return app;
  })();
  await expect(page.locator(dlg)).toBeVisible();
  await expect(page.locator('[data-testid="api-tab-environment"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="api-tab-variables"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="api-tab-yaml"]')).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(page.locator('[data-testid="api-variables-text"]')).toBeVisible();
});
