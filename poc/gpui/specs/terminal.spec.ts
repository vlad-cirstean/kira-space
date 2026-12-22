// The GPUI terminal (examples/terminal) against real programs on a private X display. Screen text
// and styles come from the hook marks, colours from the window's pixels. Needs vim, less, tmux,
// Xvfb and ImageMagick; the `claude` case runs with an empty HOME and sends no prompt.

import { afterAll, afterEach, beforeAll, describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { App, NodeInfo } from './driver';
import { channelGap, px, type Rgb } from './image';
import { Display, SCALE } from './xvfb';

const SHOTS = join(import.meta.dir, '../shots');
const WINDOW = { KIRA_POC_WINDOW: '800x400' };
const ENV = ['--env', 'LANG=C.UTF-8', '--env', 'PS1=$ '];
const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

let display: Display;
let dir: string;
let app: App | undefined;

beforeAll(async () => {
  mkdirSync(SHOTS, { recursive: true });
  dir = mkdtempSync(join(tmpdir(), 'kira-term-'));
  display = await Display.start();
});
afterEach(async () => {
  await app?.close();
  app = undefined;
});
afterAll(() => {
  display.stop();
  rmSync(dir, { recursive: true, force: true });
});

const start = async (command: string[], options: string[] = []): Promise<App> => {
  app = await display.launch(
    'terminal',
    [...ENV, ...options, '--cwd', dir, '--', ...command],
    WINDOW,
  );
  return app;
};
const script = async (body: string): Promise<App> => {
  const path = join(dir, 'script.sh');
  writeFileSync(path, body);
  return start(['bash', path]);
};

const state = async (a: App): Promise<NodeInfo> => a.node('terminal').waitVisible();
const rowNodes = async (a: App): Promise<NodeInfo[]> =>
  (await a.nodes('terminal-row:')).sort(
    (l, r) => Number(l.id.split(':')[1]) - Number(r.id.split(':')[1]),
  );
const screen = async (a: App): Promise<string[]> => (await rowNodes(a)).map((r) => r.text);

const until = async <T>(
  what: string,
  read: () => Promise<T>,
  ok: (value: T) => boolean,
  ms = 15_000,
): Promise<T> => {
  const end = Date.now() + ms;
  for (;;) {
    const value = await read();
    if (ok(value)) return value;
    if (Date.now() > end) throw new Error(`timeout: ${what}\n${JSON.stringify(value, null, 1)}`);
    await sleep(25);
  }
};
const shows = (a: App, text: string) =>
  until(
    `"${text}" on screen`,
    () => screen(a),
    (s) => s.some((l) => l.includes(text)),
  );

/** Window position of a cell's centre. */
const cellPoint = async (a: App, column: number, row: number): Promise<[number, number]> => {
  const t = await state(a);
  return [t.x + (column + 0.5) * Number(t.attrs.cellW), t.y + (row + 0.5) * Number(t.attrs.cellH)];
};
const click = async (a: App, column: number, row: number, modifiers: ('ctrl' | 'shift')[] = []) => {
  const [x, y] = await cellPoint(a, column, row);
  await a.mouse('down', x, y, modifiers);
  await a.mouse('up', x, y, modifiers);
  await a.frame();
};
const drag = async (a: App, from: [number, number], to: [number, number]) => {
  // Left quarter of the first cell and right quarter of the last, so both are inside.
  const t = await state(a);
  const quarter = Number(t.attrs.cellW) / 4;
  const [x0, y0] = await cellPoint(a, ...from);
  const [x1, y1] = await cellPoint(a, ...to);
  await a.mouse('down', x0 - quarter, y0);
  await a.mouse('move', x1 + quarter, y1);
  await a.mouse('up', x1 + quarter, y1);
  await a.frame();
};

describe('vim', () => {
  const FIXTURE = Array.from({ length: 40 }, (_, i) => `line ${i + 1}: alpha beta gamma`).join(
    '\n',
  );
  const VIM = ['vim', '-u', 'NONE', '-i', 'NONE', '-N', '-n', 'fixture.txt'];
  const tmux = (...args: string[]) =>
    execFileSync('tmux', ['-L', 'kira-spike', '-f', '/dev/null', ...args], {
      encoding: 'utf8',
      env: { ...process.env, LANG: 'C.UTF-8' },
    });

  // `kill-server` fails when no server runs.
  const reset = () => {
    try {
      tmux('kill-server');
    } catch {}
  };

  test('move, insert, split and quit match tmux', async () => {
    writeFileSync(join(dir, 'fixture.txt'), `${FIXTURE}\n`);
    const a = await start(VIM);
    await shows(a, 'line 1:');
    const t = await state(a);
    const { cols, rows } = t.attrs;
    reset();
    tmux(
      'new-session',
      '-d',
      '-s',
      's',
      '-x',
      cols as string,
      '-y',
      rows as string,
      '-c',
      dir,
      `env TERM=xterm-256color ${VIM.join(' ')}`,
    );
    await sleep(500);

    // [keys for the GPUI window, the same keys for tmux]
    const steps: [() => Promise<unknown>, string[]][] = [
      // The window's PTY starts at 80x24 and is resized, which drops vim's file message.
      [() => a.press('ctrl-l'), ['C-l']],
      [() => a.type('jjw'), ['-l', 'jjw']],
      [() => a.type('iHELLO '), ['-l', 'iHELLO ']],
      [() => a.press('escape'), ['Escape']],
      [() => a.type(':split'), ['-l', ':split']],
      [() => a.press('enter'), ['Enter']],
      [() => a.type('G'), ['-l', 'G']],
      [() => a.press('ctrl-w'), ['C-w']],
      [() => a.type('j'), ['-l', 'j']],
      [() => a.press('down'), ['Down']],
    ];
    const expected = () =>
      tmux('capture-pane', '-p', '-t', 's')
        .split('\n')
        .slice(0, Number(rows))
        .map((l) => l.trimEnd());
    try {
      for (const [here, there] of steps) {
        await here();
        tmux('send-keys', '-t', 's', ...there);
        await sleep(200);
        const want = expected();
        const got = await until(
          `screen after tmux ${there.join(' ')}`,
          () => screen(a),
          (s) => JSON.stringify(s) === JSON.stringify(want),
          5_000,
        ).catch(async () => screen(a));
        expect(got).toEqual(want);
      }
      display.shot(join(SHOTS, 'terminal-vim.png'));
      await a.type(':qa!');
      await a.press('enter');
      await until(
        'vim exit',
        () => state(a),
        (s) => s.attrs.ended === 'true',
      );
    } finally {
      reset();
    }
  }, 90_000);
});

test('less: search, scroll by keys and wheel', async () => {
  const lines = Array.from({ length: 500 }, (_, i) =>
    i === 299 ? 'line 300 NEEDLE' : `line ${i + 1}`,
  );
  writeFileSync(join(dir, 'pages.txt'), `${lines.join('\n')}\n`);
  const a = await start(['less', 'pages.txt']);
  await shows(a, 'line 1');
  const rows = Number((await state(a)).attrs.rows);
  const top = (text: string) =>
    until(
      `top row ${text}`,
      () => screen(a),
      (s) => s[0] === text,
    );

  await a.type('j');
  await top('line 2');
  await a.press('pagedown');
  await top(`line ${rows + 1}`);
  await a.type('/NEEDLE');
  await a.press('enter');
  await top('line 300 NEEDLE');
  display.shot(join(SHOTS, 'terminal-less.png'));
  const [x, y] = await cellPoint(a, 10, 5);
  const cellH = Number((await state(a)).attrs.cellH);
  await a.wheel(x, y, 0, 3 * cellH);
  await top('line 303');
  await a.wheel(x, y, 0, -5 * cellH);
  await top('line 298');
  await a.type('q');
  await until(
    'less exit',
    () => state(a),
    (s) => s.attrs.ended === 'true',
  );
}, 60_000);

test('claude draws its start screen and redraws on resize', async () => {
  const home = mkdtempSync(join(dir, 'home-'));
  const bin = execFileSync('which', ['claude'], { encoding: 'utf8' }).trim();
  const node = execFileSync('which', ['node'], { encoding: 'utf8' }).trim();
  const path = `${join(node, '..')}:${join(bin, '..')}:/usr/bin:/bin`;
  const a = await start([
    'env',
    '-i',
    `HOME=${home}`,
    `PATH=${path}`,
    'TERM=xterm-256color',
    'LANG=C.UTF-8',
    bin,
  ]);
  const drawn = (s: string[]) => s.filter((l) => l.trim()).length >= 5;
  await until('claude start screen', () => screen(a), drawn, 40_000);
  await sleep(2_000);
  const before = await state(a);
  console.log(`claude ${before.attrs.cols}x${before.attrs.rows}\n${(await screen(a)).join('\n')}`);
  display.shot(join(SHOTS, 'terminal-claude.png'));
  await a.resize(1000, 600);
  await until(
    'new size',
    () => state(a),
    (s) => Number(s.attrs.cols) > Number(before.attrs.cols),
  );
  const parsed = Number((await state(a)).attrs.parsed);
  await until(
    'redraw',
    () => state(a),
    (s) => Number(s.attrs.parsed) >= parsed,
  );
  await sleep(2_000);
  expect(Number((await state(a)).attrs.parsed)).toBeGreaterThan(Number(before.attrs.parsed));
  expect(drawn(await screen(a))).toBe(true);
  expect((await state(a)).attrs.ended).toBe('false');
  display.shot(join(SHOTS, 'terminal-claude-resized.png'));
}, 90_000);

test('colours, styles, wide characters and box drawing', async () => {
  const rows = [
    '\\e[31mR16 ansi red',
    '\\e[1;31mBRIGHT bold red',
    '\\e[38;5;208mC256 orange',
    '\\e[38;2;10;200;120mTRUE colour',
    '\\e[1mBOLD',
    '\\e[3mITALIC',
    '\\e[4mUNDERLINE',
    '\\e[7mINVERSE',
    '\\e[41mON RED',
    '\\e[48;5;21mON BLUE256',
    '世界A wide',
    '🎉 emoji',
    '┌──┬──┐',
    '│  │  │',
    '└──┴──┘',
  ];
  const body = rows.map((r) => `printf '${r}\\e[0m\\n'`).join('\n');
  const a = await script(`printf '\\e[?25l'\n${body}\nsleep 100\n`);
  await shows(a, '└──┴──┘');
  const marks = await rowNodes(a);
  const row = (i: number) => marks[i] as NodeInfo;

  expect([0, 1, 2, 3].map((i) => row(i).color)).toEqual([
    '#cc0000',
    '#ef2929',
    '#ff8700',
    '#0ac878',
  ]);
  expect(row(4).attrs.bold).toBe('true');
  expect(row(5).attrs.italic).toBe('true');
  expect(row(6).attrs.underline).toBe('true');
  expect(row(7).attrs.inverse).toBe('true');
  expect(row(7).background).toBe(row(10).color);
  expect([row(8).background, row(9).background]).toEqual(['#cc0000', '#0000ff']);
  expect(row(10).text).toBe('世界A wide');
  expect(row(10).attrs.wide).toBe('0,2');
  expect(row(11).attrs.wide).toBe('0');
  expect(row(12).text).toBe('┌──┬──┐');

  const image = display.shot(join(SHOTS, 'terminal-colors.png'));
  const t = await state(a);
  const [cw, ch] = [Number(t.attrs.cellW), Number(t.attrs.cellH)];
  const rgb = (hex: string): Rgb =>
    [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16)) as Rgb;
  // Pixels within 8 per channel of `colour` in the first `columns` cells of a row.
  const count = (i: number, columns: number, colour: string): number => {
    let n = 0;
    for (let y = (t.y + i * ch) * SCALE; y < (t.y + (i + 1) * ch) * SCALE; y++) {
      for (let x = t.x * SCALE; x < (t.x + columns * cw) * SCALE; x++) {
        if (channelGap(px(image, Math.floor(x), Math.floor(y)), rgb(colour)) <= 8) n++;
      }
    }
    return n;
  };
  for (const i of [0, 1, 2, 3]) expect(count(i, 3, row(i).color)).toBeGreaterThan(10);
  for (const i of [7, 8, 9]) {
    expect(count(i, 3, row(i).background as string)).toBeGreaterThan(300);
  }
  // Box lines join: the top rule is unbroken across its seven cells.
  const rule = Math.floor((t.y + 12.5 * ch) * SCALE);
  const lit = (x: number) =>
    [-2, -1, 0, 1, 2].some((dy) => channelGap(px(image, x, rule + dy), rgb('#141417')) > 40);
  const gaps: number[] = [];
  for (let x = Math.ceil((t.x + 0.5 * cw) * SCALE); x < (t.x + 6.5 * cw) * SCALE; x++) {
    if (!lit(x)) gaps.push(x);
  }
  expect(gaps).toEqual([]);
}, 60_000);

test('selection across a wrapped line, scrollback and resize', async () => {
  const long = Array.from({ length: 300 }, (_, i) => String.fromCharCode(97 + (i % 26))).join('');
  const a = await script(`seq 1 6000\nprintf '%s\\n' ${long}\necho END\nsleep 100\n`);
  await shows(a, 'END');
  const before = await state(a);
  const cols = Number(before.attrs.cols);
  expect(before.attrs.history).toBe('5000');

  const lines = await screen(a);
  const first = lines.findIndex((l) => l.startsWith('abcdefgh'));
  await drag(a, [5, first], [9, first + 1]);
  await a.setClipboard('');
  await a.press('ctrl-shift-c');
  expect(await a.clipboard()).toBe(long.slice(5, cols + 10));
  display.shot(join(SHOTS, 'terminal-selection.png'));

  const [x, y] = await cellPoint(a, 0, 0);
  const cellH = Number(before.attrs.cellH);
  await a.wheel(x, y, 0, -6000 * cellH);
  const top = await until(
    'top of history',
    () => state(a),
    (s) => s.attrs.offset === '5000',
  );
  // 6000 numbers, the wrapped rows and two more lines, less what the screen and history hold.
  const total = 6000 + Math.ceil(long.length / cols) + 2;
  const oldest = total - 5000 - Number(top.attrs.rows) + 1;
  expect((await screen(a))[0]).toBe(String(oldest));
  await a.wheel(x, y, 0, 6000 * cellH);
  await until(
    'bottom',
    () => state(a),
    (s) => s.attrs.offset === '0',
  );

  await a.resize(500, 300);
  await until(
    'narrow',
    () => state(a),
    (s) => Number(s.attrs.cols) < cols,
  );
  await shows(a, 'END');
  await a.resize(800, 400);
  await until(
    'wide again',
    () => state(a),
    (s) => Number(s.attrs.cols) === cols,
  );
  await shows(a, 'END');
  expect((await screen(a)).some((l) => l === long.slice(0, cols))).toBe(true);
}, 90_000);

test('paste with and without bracketed mode strips control characters', async () => {
  const a = await script(
    [
      'stty -echo',
      "printf '\\e[?2004hON\\n'",
      'IFS= read -r one; IFS= read -r two',
      'printf "%s\\n%s\\n" "$one" "$two" | cat -v',
      "printf '\\e[?2004lOFF\\n'",
      'IFS= read -r one; IFS= read -r two',
      'printf "%s\\n%s\\n" "$one" "$two" | cat -v',
      'sleep 100',
    ].join('\n'),
  );
  const clipboard = 'a\x1b[201~rm\x07\x00\nb';
  await shows(a, 'ON');
  await a.setClipboard(clipboard);
  await a.press('ctrl-shift-v');
  await a.press('enter');
  await shows(a, 'b^[[201~');
  expect(await screen(a)).toContain('^[[200~a[201~rm');
  await shows(a, 'OFF');
  await a.press('ctrl-shift-v');
  await a.press('enter');
  const got = await until(
    'plain paste',
    () => screen(a),
    (s) => s.indexOf('b', s.indexOf('OFF')) > 0,
  );
  expect(got.slice(got.indexOf('OFF') + 1, got.indexOf('OFF') + 3)).toEqual(['a[201~rm', 'b']);
}, 60_000);

test('primary modifier and click records OSC 8 and plain links', async () => {
  const a = await script(
    [
      "printf '\\e]8;;https://example.com/osc\\e\\\\LINKTEXT\\e]8;;\\e\\\\\\n'",
      "echo 'see https://example.org/path?q=1.'",
      "printf '\\e]8;;file:///etc/hostname\\e\\\\LOCAL\\e]8;;\\e\\\\\\n'",
      'sleep 100',
    ].join('\n'),
  );
  await shows(a, 'LOCAL');
  const link = async () => (await state(a)).attrs.link;
  await click(a, 2, 0);
  expect(await link()).toBe('');
  await click(a, 2, 0, ['ctrl']);
  expect(await link()).toBe('https://example.com/osc');
  await click(a, 10, 1, ['ctrl']);
  expect(await link()).toBe('https://example.org/path?q=1');
  await click(a, 2, 2, ['ctrl']);
  expect(await link()).toBe('https://example.org/path?q=1');
}, 60_000);

test('a recorded byte stream replays', async () => {
  const path = join(dir, 'record.bin');
  writeFileSync(path, '\x1b[2J\x1b[Hfirst\r\n\x1b[32msecond\x1b[0m\r\n');
  app = await display.launch('terminal', ['--replay', path], WINDOW);
  await shows(app, 'second');
  expect((await rowNodes(app))[1]?.color).toBe('#4e9a06');
}, 60_000);

// Thresholds are the spike's limits. Numbers are printed for the results file.
test('50 MB of output: no long stall, input survives, memory stays bounded', async () => {
  const MB = 1 << 20;
  const path = join(dir, 'big.txt');
  execFileSync('bash', ['-c', `base64 /dev/urandom | head -c ${50 * MB} > ${path}`]);
  const a = await script(
    [
      'stty -echo',
      'echo READY',
      'for i in 1 2; do',
      `  read -r _; cat ${path}; echo; echo DONE$i`,
      '  IFS= read -rsn1 k; echo "got$i:$k"',
      'done',
      'sleep 100',
    ].join('\n'),
  );
  await shows(a, 'READY');
  // When the row ending the output and the echoed key first show, read from the same snapshots.
  const finish = async (run: number): Promise<[number, number]> => {
    let done = 0;
    for (;;) {
      const lines = await screen(a);
      const now = performance.now();
      if (!done && lines.includes(`DONE${run}`)) done = now;
      if (done && lines.includes(`got${run}:k`)) return [done, now];
      await sleep(5);
    }
  };
  const startRss = Number((await state(a)).attrs.rssKb);
  for (const run of [1, 2]) {
    await a.press('ctrl-f9');
    const began = performance.now();
    await a.press('enter');
    await sleep(200);
    await a.type('k');
    expect(await screen(a)).not.toContain(`DONE${run}`);
    const [done, echoed] = await finish(run);
    const after = (await state(a)).attrs;
    const gap = Number(after.maxGapMs);
    console.log(
      `run ${run}: ${Math.round(done - began)} ms, largest gap ${gap} ms, ` +
        `key echoed ${Math.round(echoed - done)} ms after the end, ` +
        `rss ${startRss} -> ${after.rssKb} KiB, history ${after.history}`,
    );
    expect(gap).toBeLessThanOrEqual(100);
    expect(echoed - done).toBeLessThanOrEqual(100);
  }
  // Scrollback holds 5,000 lines of the window's width.
  expect(Number((await state(a)).attrs.rssKb) - startRss).toBeLessThan(150 * 1024);
}, 300_000);
