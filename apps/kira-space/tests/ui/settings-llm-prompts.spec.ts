import type { ContractJson } from '@workbench/testing/ui/contract';
import {
  previewAnswer,
  promptBadges,
  promptEditor,
  promptEditorText,
  promptRow,
  typeDraft,
} from '@workbench/testing/ui/llmPrompts';
import { expect, test, type UiPage } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitEvent } from './support/mockRuntime';

// The contract holds one entry per answer, so the full list is built around it.

const SCENARIO = 'llm-prompts';
const listed = contract<ContractJson>(SCENARIO, 'LlmPromptsService.List#entry');
const saved = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Save#entry');
const parts = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Preview#parts');
const findings = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Preview#errors');
const suffixListed = contract<ContractJson>(SCENARIO, 'LlmPromptsService.List#suffix');
const suffixParts = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Preview#suffixNoGit');
const suffixSaved = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Save#suffixNoGit');
const refused = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Save#invalid');
const briefListed = contract<ContractJson>(SCENARIO, 'LlmPromptsService.List#brief');
const briefParts = contract<ContractJson>(SCENARIO, 'LlmPromptsService.Preview#brief');

const DEFAULT_TEXT = 'Default send-back text.';
const STATUS_DEFAULT = '{{range .Results}}{{.ID}} {{end}}';
const BROKEN_DRAFT = '{{.From}} {{.Missing}}';
const BROKEN_STATUS = '{{range .Results}}{{.Nope}}{{end}}';
const CONFLICT = {
  code: 'E_CONFLICT',
  message: 'The prompt changed elsewhere. Refresh and apply your edit again.',
};

const editID: string = listed.id;
const statusID = 'headless.tool.finish_step.arg.status';
const editText: string = saved.text;

const sendBack = { ...listed, defaultText: DEFAULT_TEXT, text: DEFAULT_TEXT };
const sendBackEdited = { ...saved, defaultText: DEFAULT_TEXT };
const gate = {
  ...listed,
  id: 'dbmcp.instructions',
  kind: 'instructions',
  titleKey: 'llmPrompts.entry.dbmcpInstructions.title',
  purposeKey: 'llmPrompts.entry.dbmcpInstructions.description',
  usedByKey: 'llmPrompts.entry.dbmcpInstructions.usedBy.body',
  hash: 'gate-hash',
  vars: [],
  defaultText: 'Explore connections first.',
  text: 'Explore connections first.',
};
const finishStep = {
  ...listed,
  id: 'headless.tool.finish_step',
  kind: 'tool',
  name: 'finish_step',
  titleKey: '',
  purposeKey: '',
  usedByKey: '',
  hash: 'finish-step-hash',
  vars: [],
  defaultText: 'Report how this step ended.',
  text: 'Report how this step ended.',
};
const status = {
  ...listed,
  id: statusID,
  kind: 'argument',
  parent: finishStep.id,
  field: 'status',
  name: 'status',
  titleKey: '',
  purposeKey: '',
  usedByKey: '',
  hash: 'status-hash',
  vars: [{ name: 'Results', required: true, example: '[]' }],
  defaultText: STATUS_DEFAULT,
  text: STATUS_DEFAULT,
};

const SUFFIX_DEFAULT = 'Git: run any git or gh command in Bash.';
const suffix = { ...suffixListed, defaultText: SUFFIX_DEFAULT, text: SUFFIX_DEFAULT };
const suffixEdited = { ...suffixSaved, defaultText: SUFFIX_DEFAULT };
const NO_GIT: string = suffixSaved.text;

const promptList = (...prompts: ContractJson[]) => ({ prompts, storeError: '', revision: 0 });
const fresh = promptList(gate, sendBack, finishStep, status);
const afterSave = promptList(gate, sendBackEdited, finishStep, status);
const afterReset = fresh;

const noFindings = { errors: [], parts: [] };

/** Saves the settings dialog, expects the one change sent, and reopens the prompts. */
async function saveExpecting(
  window: UiPage,
  control: Parameters<typeof calls>[0],
  change: { id: string; text: string; baseHash: string },
): Promise<void> {
  await window.locator('[data-testid="settings-save"]').click();
  await expect(window.locator('[data-testid="settings-dialog"]')).toHaveCount(0);
  const [save] = calls(control, IPC.llmPromptsSave);
  expect(save.args).toEqual({ changes: [change] });
  await openPrompts(window);
}

async function openPrompts(page: UiPage): Promise<void> {
  await emitEvent(page, IPC.openSettings, undefined);
  await page.locator('[data-testid="settings-section-Prompts"]').click();
}

const previewOf = (id: string, text: string | undefined, response: unknown) =>
  previewAnswer(IPC.llmPromptsPreview, id, text, response);

test('lists this app’s prompts; an unedited prompt has no badge', async ({ relaunch }) => {
  const { window } = await relaunch({
    control: [{ channel: IPC.llmPromptsList, response: fresh }],
  });
  await openPrompts(window);

  await expect(window.locator('[data-testid="llm-prompt-row"]')).toHaveCount(3);
  await expect(promptRow(window, gate.id)).toContainText('Studio MCP instructions');
  await expect(promptRow(window, editID)).toContainText('Step sent back message');
  await expect(promptRow(window, finishStep.id)).toContainText('finish_step');
  await expect(promptBadges(window, gate.id)).toHaveCount(0);
  await expect(
    window.locator(`[data-testid="llm-prompt-detail"][data-id="${gate.id}"]`),
  ).toBeVisible();
});

test('lists and previews the session start brief', async ({ relaunch }) => {
  const brief: ContractJson = { ...briefListed, defaultText: 'Brief.', text: 'Brief.' };
  const { window } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: promptList(gate, brief) },
      previewOf(brief.id, undefined, briefParts),
    ],
  });
  await openPrompts(window);
  await expect(promptRow(window, brief.id)).toContainText('Brief at session start');
  await promptRow(window, brief.id).click();
  await window.locator('[data-testid="llm-prompt-tab-preview"]').click();

  await expect(window.locator('[data-testid="llm-prompt-preview"]')).toContainText(
    // The preview draws one element per line, so its text carries no newlines.
    briefParts.parts
      .map((p: ContractJson) => (p.var === '' ? p.text : p.value))
      .join('')
      .replaceAll('\n', ''),
  );
});

test('a broken draft shows the findings and blocks Save', async ({ relaunch }) => {
  const { window } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: fresh },
      previewOf(editID, undefined, noFindings),
      previewOf(editID, BROKEN_DRAFT, findings),
    ],
  });
  await openPrompts(window);
  await promptRow(window, editID).click();
  await expect(window.locator('[data-testid="llm-prompt-error"]')).toHaveCount(0);

  await typeDraft(window, BROKEN_DRAFT);

  const errors = window.locator('[data-testid="llm-prompt-error"]');
  await expect(errors).toHaveCount(findings.errors.length);
  for (const [i, problem] of findings.errors.entries()) {
    await expect(errors.nth(i)).toContainText(problem.message);
  }
  await expect(window.locator('[data-testid="settings-save"]')).toBeDisabled();
});

test('a valid draft previews with variable chips and saves the contract payload', async ({
  relaunch,
}) => {
  const { window, control } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: fresh },
      { channel: IPC.llmPromptsList, response: afterSave },
      previewOf(editID, undefined, noFindings),
      previewOf(editID, editText, parts),
      { channel: IPC.llmPromptsSave, response: afterSave },
    ],
  });
  await openPrompts(window);
  await promptRow(window, editID).click();
  await typeDraft(window, editText);
  await expect(promptBadges(window, editID)).toHaveText('Edited');

  await window.locator('[data-testid="llm-prompt-tab-preview"]').click();
  const preview = window.locator('[data-testid="llm-prompt-preview"]');
  const chips = preview.locator('[data-testid="var-chip"]');
  const resolved = parts.parts.filter((p: ContractJson) => p.var !== '');
  await expect(chips).toHaveCount(resolved.length);
  for (const [i, p] of resolved.entries()) {
    await expect(chips.nth(i)).toHaveAttribute('data-var', p.var);
    await expect(chips.nth(i)).toContainText(p.value);
  }
  await expect(preview).toContainText(
    parts.parts.map((p: ContractJson) => (p.var === '' ? p.text : p.value)).join(''),
  );

  await saveExpecting(window, control, { id: editID, text: editText, baseHash: listed.hash });
  await expect(promptBadges(window, editID)).toHaveText('Edited');
});

test('a refused save shows the failure, keeps the dialog and the draft', async ({ relaunch }) => {
  const { window, control } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: fresh },
      {
        channel: IPC.llmPromptsSave,
        error: { code: refused.code, message: refused.message, details: refused.details },
      },
    ],
  });
  await openPrompts(window);
  await promptRow(window, finishStep.id).click();
  const field = window
    .locator(`[data-testid="llm-prompt-arg"][data-id="${statusID}"]`)
    .getByRole('textbox');
  await field.fill(BROKEN_STATUS);

  await window.locator('[data-testid="settings-save"]').click();

  await expect(window.locator('[data-testid="settings-save-error"]')).toHaveText(refused.message);
  await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();
  await expect(field).toHaveValue(BROKEN_STATUS);
  const [save] = calls(control, IPC.llmPromptsSave);
  expect(save.args).toEqual({
    changes: [{ id: statusID, text: BROKEN_STATUS, baseHash: status.hash }],
  });
});

test('reset restores the default; saving it clears the badge', async ({ relaunch }) => {
  const { window, control } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: afterSave },
      { channel: IPC.llmPromptsList, response: afterReset },
      { channel: IPC.llmPromptsSave, response: afterReset },
    ],
  });
  await openPrompts(window);
  await promptRow(window, editID).click();
  await expect(promptBadges(window, editID)).toHaveText('Edited');
  await expect.poll(() => promptEditorText(promptEditor(window))).toBe(editText);

  await window.locator('[data-testid="llm-prompt-reset"]').click();

  await expect.poll(() => promptEditorText(promptEditor(window))).toBe(DEFAULT_TEXT);
  await expect(promptBadges(window, editID)).toHaveCount(0);
  await saveExpecting(window, control, { id: editID, text: DEFAULT_TEXT, baseHash: saved.hash });
  await expect(promptBadges(window, editID)).toHaveCount(0);
});

test('a conflict shows the error and keeps the draft', async ({ relaunch }) => {
  const { window } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: fresh },
      { channel: IPC.llmPromptsSave, error: CONFLICT },
    ],
  });
  await openPrompts(window);
  await promptRow(window, editID).click();
  await typeDraft(window, editText);

  await window.locator('[data-testid="settings-save"]').click();

  await expect(window.locator('[data-testid="settings-save-error"]')).toHaveText(CONFLICT.message);
  await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();
  await expect.poll(() => promptEditorText(promptEditor(window))).toBe(editText);
});

test('an override of the tools notice without the git fragments saves', async ({ relaunch }) => {
  const list = promptList(gate, sendBack, finishStep, status, suffix);
  const { window, control } = await relaunch({
    control: [
      { channel: IPC.llmPromptsList, response: list },
      {
        channel: IPC.llmPromptsList,
        response: promptList(gate, sendBack, finishStep, status, suffixEdited),
      },
      previewOf(suffixListed.id, undefined, noFindings),
      previewOf(suffixListed.id, NO_GIT, suffixParts),
      {
        channel: IPC.llmPromptsSave,
        response: promptList(gate, sendBack, finishStep, status, suffixEdited),
      },
    ],
  });
  await openPrompts(window);
  await promptRow(window, suffixListed.id).click();
  await typeDraft(window, NO_GIT);

  await expect(window.locator('[data-testid="llm-prompt-error"]')).toHaveCount(0);
  await expect(window.locator('[data-testid="settings-save"]')).toBeEnabled();
  await saveExpecting(window, control, {
    id: suffixListed.id,
    text: NO_GIT,
    baseHash: suffixListed.hash,
  });
  await expect(promptBadges(window, suffixListed.id)).toHaveText('Edited');
});
