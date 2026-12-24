// Window features of the `windows` example: each surface opens and closes, Escape returns the
// focus, state shows in both windows, and the global shortcut fires while another program's window
// has the keyboard. X11 only.

import { afterAll, beforeAll, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { binary } from './cargo';
import { type App, launch, type NodeInfo } from './driver';

const BINARY = binary('windows');

let app: App;
let display: string;

beforeAll(async () => {
  app = await launch('windows');
  display =
    app.log.find((l) => l.startsWith('display: '))?.slice('display: '.length) ?? 'no display line';
}, 900_000);

afterAll(async () => {
  await app.close();
});

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

// Retries `read` until it answers something truthy; a window not yet open rejects.
const until = async <T>(read: () => Promise<T>, what: string): Promise<NonNullable<T>> => {
  const end = Date.now() + 10_000;
  for (;;) {
    const value = await read().catch(() => undefined);
    if (value) return value as NonNullable<T>;
    if (Date.now() > end) throw new Error(`timeout: ${what}\n${app.log.join('\n')}`);
    await sleep(50);
  }
};

const shows = (target: App, id: string, text: string) =>
  until(async () => (await target.find(id))?.text === text, `${id} to show "${text}"`);

const appears = (target: App, id: string): Promise<NodeInfo> =>
  until(() => target.find(id), `${id} to appear`);

const disappears = (id: string) =>
  until(async () => (await app.find(id)) === null, `${id} to disappear`);

const closed = (index: number) =>
  until(
    () =>
      app
        .inWindow(index)
        .frame()
        .then(
          () => false,
          () => true,
        ),
    `window ${index} to close`,
  );

const click = async (target: App, id: string, button: 'left' | 'right' = 'left') => {
  await appears(target, id);
  await target.node(id).click({ button });
};

test('state is shared, and closing the second window leaves the first alive', async () => {
  await click(app, 'btn-second');
  const second = app.inWindow(1);
  await shows(second, 'count', 'count 0');
  await shows(app, 'windows', 'windows 2');
  await click(app, 'btn-increment');
  await shows(second, 'count', 'count 1');
  await click(second, 'btn-increment');
  await shows(app, 'count', 'count 2');
  await second
    .node('btn-close')
    .click()
    .catch(() => {});
  await closed(1);
  await shows(app, 'windows', 'windows 1');
  await click(app, 'btn-increment');
  await shows(app, 'count', 'count 3');
}, 60_000);

test('Escape closes the dialog and the focus returns', async () => {
  await shows(app, 'focus', 'focused true');
  await click(app, 'btn-dialog');
  await appears(app, 'dialog-body');
  await shows(app, 'focus', 'focused false');
  await app.press('escape');
  await disappears('dialog-body');
  await shows(app, 'focus', 'focused true');
}, 60_000);

test('context menu opens, closes with Escape and runs its item', async () => {
  await click(app, 'context-area', 'right');
  await appears(app, 'context-increment');
  await app.press('escape');
  await disappears('context-increment');
  await shows(app, 'focus', 'focused true');
  await click(app, 'context-area', 'right');
  await click(app, 'context-increment');
  await disappears('context-increment');
  await shows(app, 'count', 'count 4');
}, 60_000);

test('app menu runs an item from the keyboard', async () => {
  const bar = await appears(app, 'menu-bar');
  const x = bar.x + 16;
  const y = bar.y + bar.h / 2;
  await app.mouse('move', x, y);
  await app.mouse('down', x, y);
  await app.mouse('up', x, y);
  await app.frame();
  // From "File" to "Count", whose one item is "Increment".
  await app.press('right');
  await app.press('down');
  await app.press('enter');
  await shows(app, 'count', 'count 5');
  await shows(app, 'focus', 'focused true');
}, 60_000);

test('popup opens, shows the shared state and closes with Escape', async () => {
  await click(app, 'btn-popup');
  const popup = app.inWindow(2);
  await shows(popup, 'popup-body', 'Popup, count 5');
  await popup.press('escape');
  await closed(2);
  await shows(app, 'windows', 'windows 1');
  await shows(app, 'focus', 'focused true');
}, 60_000);

test('the shortcut fires once while another window has the focus', async () => {
  await shows(app, 'shortcut', 'shortcut CmdOrCtrl+Shift+K registered');
  await shows(app, 'fired', 'fired 0');
  const sent = sendChord();
  expect(sent).toStartWith('sent with focus on window');
  await shows(app, 'fired', 'fired 1');
  await shows(app.inWindow(3), 'popup-body', 'Popup, count 5');
  await sleep(500);
  await shows(app, 'fired', 'fired 1');
  await app.inWindow(3).press('escape');
  await closed(3);
}, 60_000);

const sendChord = () =>
  execFileSync(BINARY, ['--send-chord'], {
    env: { ...process.env, DISPLAY: display },
    encoding: 'utf8',
  });

test('a replaced or released chord fires no more, and can be taken back', async () => {
  await click(app, 'btn-chord-other');
  await shows(app, 'shortcut', 'shortcut CmdOrCtrl+Shift+J registered');
  sendChord();
  await sleep(500);
  await shows(app, 'fired', 'fired 1');
  await click(app, 'btn-chord');
  await click(app, 'btn-chord-release');
  await shows(app, 'shortcut', 'shortcut CmdOrCtrl+Shift+K released');
  sendChord();
  await sleep(500);
  await shows(app, 'fired', 'fired 1');
  // The last test wants the chord held.
  await click(app, 'btn-chord');
  await shows(app, 'shortcut', 'shortcut CmdOrCtrl+Shift+K registered');
}, 60_000);

test('a second holder of the chord gets a visible error and keeps running', async () => {
  const other = await launch('windows', [], { DISPLAY: display, KIRA_POC_HOST: 'direct' });
  try {
    const status = await appears(other, 'shortcut');
    expect(status.text).toStartWith('shortcut CmdOrCtrl+Shift+K failed:');
    await click(other, 'btn-increment');
    await shows(other, 'count', 'count 1');
  } finally {
    await other.close();
  }
}, 120_000);
