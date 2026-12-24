// The terminal of the real app against real programs on a private X display: a PTY of the real
// backend, keys and clicks through X. Needs vim, less, tmux, Xvfb, openbox and Go; the `claude`
// case runs with an empty HOME, sends no prompt and reaches no Anthropic service.

import { describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { type App, find, type Node, rows, sleep, until, useStage } from './desktop';

let app: App;
const stage = useStage(() => app);

// The PTY starts at 80x24 and follows the window's size a moment later.
const SIZE = 'sleep 1\nstty size > "$HOME/size"';

const start = async (body: string): Promise<void> => {
  app = await stage().launch({ shell: body });
};
const screen = async () => rows(await app.look(0));
const shows = (text: string) =>
  until(`"${text}" on screen`, screen, (lines) => lines.some((line) => line.includes(text)));
const size = async (): Promise<{ rows: number; cols: number }> => {
  const path = join(app.home, 'size');
  await until(
    'the terminal size',
    async () => existsSync(path) && readFileSync(path, 'utf8').trim() !== '',
    Boolean,
  );
  const [lines, cols] = readFileSync(path, 'utf8').trim().split(' ').map(Number);
  return { rows: lines as number, cols: cols as number };
};
const gridRows = async (): Promise<Node[]> => find(await app.look(0), 'terminal-row');
/** The window position of a cell's centre, `cols` cells wide. */
const cellPoint = async (cols: number, column: number, row: number): Promise<[number, number]> => {
  const [first] = await gridRows();
  if (!first) throw new Error('no grid');
  const { x, y, w, h } = first.box;
  return [x + ((column + 0.5) * w) / cols, y + (row + 0.5) * h];
};
const ended = () => app.waitFor('repo-terminal-footer', 0);

describe('vim', () => {
  const FIXTURE = Array.from({ length: 40 }, (_, i) => `line ${i + 1}: alpha beta gamma`).join(
    '\n',
  );
  const VIM = 'vim -u NONE -i NONE -N -n fixture.txt';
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
    await start(`${SIZE}\nexec ${VIM}`);
    writeFileSync(join(app.home, 'fixture.txt'), `${FIXTURE}\n`);
    await app.openTerminal('line 1:');
    const { rows: height, cols } = await size();
    reset();
    tmux(
      'new-session',
      '-d',
      '-s',
      's',
      '-x',
      String(cols),
      '-y',
      String(height),
      '-c',
      app.home,
      `env TERM=xterm-256color ${VIM}`,
    );
    await sleep(500);

    // [keys for the app, the same keys for tmux]
    const steps: [() => Promise<unknown>, string[]][] = [
      // The resize from the PTY's first size drops vim's file message.
      [() => app.key('ctrl-l', 0), ['C-l']],
      [() => app.type('jjw', 0), ['-l', 'jjw']],
      [() => app.type('iHELLO ', 0), ['-l', 'iHELLO ']],
      [() => app.key('escape', 0), ['Escape']],
      [() => app.type(':split', 0), ['-l', ':split']],
      [() => app.key('enter', 0), ['Enter']],
      [() => app.type('G', 0), ['-l', 'G']],
      // Not `ctrl-w`: in the app that closes the tab.
      [() => app.type(':wincmd j', 0), ['-l', ':wincmd j']],
      [() => app.key('enter', 0), ['Enter']],
      [() => app.key('down', 0), ['Down']],
    ];
    const expected = () =>
      tmux('capture-pane', '-p', '-t', 's')
        .split('\n')
        .slice(0, height)
        .map((line) => line.trimEnd());
    try {
      for (const [here, there] of steps) {
        await here();
        tmux('send-keys', '-t', 's', ...there);
        await sleep(200);
        const want = expected();
        const got = await until(
          `screen after tmux ${there.join(' ')}`,
          screen,
          (lines) => JSON.stringify(lines) === JSON.stringify(want),
          5_000,
        ).catch(screen);
        expect(got).toEqual(want);
      }
      await app.line(':qa!', 0);
      await ended();
    } finally {
      reset();
    }
  }, 120_000);
});

test('less: search, scroll by keys and wheel', async () => {
  const lines = Array.from({ length: 500 }, (_, i) =>
    i === 299 ? 'line 300 NEEDLE' : `line ${i + 1}`,
  );
  await start(`${SIZE}\nexec less pages.txt`);
  writeFileSync(join(app.home, 'pages.txt'), `${lines.join('\n')}\n`);
  await app.openTerminal('line 1');
  const { rows: height, cols } = await size();
  const topLine = async () => Number((await screen())[0]?.split(' ')[1]);
  const top = (text: string) => until(`top row ${text}`, screen, (shown) => shown[0] === text);

  await app.type('j', 0);
  await top('line 2');
  await app.key('pagedown', 0);
  await top(`line ${height + 1}`);
  await app.type('/NEEDLE', 0);
  await app.key('enter', 0);
  await top('line 300 NEEDLE');
  // How far one notch scrolls is the system's: down goes forward, up goes back.
  const [x, y] = await cellPoint(cols, 10, 5);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: 40 });
  const down = await until('wheel down', topLine, (line) => line > 300);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: -80 });
  await until('wheel up', topLine, (line) => line < down);
  await app.type('q', 0);
  await ended();
}, 90_000);

// The Bedrock switches skip the Anthropic connectivity check and login; the dead proxy refuses
// whatever is left.
const CLAUDE_OFFLINE = [
  'CLAUDE_CODE_USE_BEDROCK=1',
  'CLAUDE_CODE_SKIP_BEDROCK_AUTH=1',
  'AWS_REGION=us-east-1',
  'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1',
  'HTTPS_PROXY=http://127.0.0.1:9',
  'HTTP_PROXY=http://127.0.0.1:9',
].join(' ');

test('claude draws its start screen and redraws on resize', async () => {
  const which = (name: string) => execFileSync('which', [name], { encoding: 'utf8' }).trim();
  const [bin, node] = [which('claude'), which('node')];
  const path = `${join(node, '..')}:${join(bin, '..')}:/usr/bin:/bin`;
  await start(
    [
      'mkdir -p "$HOME/claude"',
      `exec env -i HOME="$HOME/claude" PATH=${path} TERM=xterm-256color LANG=C.UTF-8 ${CLAUDE_OFFLINE} ${bin}`,
    ].join('\n'),
  );
  await app.openTerminal('');
  const drawn = (shown: string[]) => shown.filter((line) => line.trim()).length >= 5;
  await until('claude start screen', screen, drawn, 40_000);
  await sleep(2_000);
  const width = async () => (await gridRows())[0]?.box.w ?? 0;
  const before = await width();
  await app.send('resize', { window: 0, width: 1500, height: 900 });
  await until('a wider grid', width, (now) => now > before);
  await sleep(2_000);
  // Its box spans the terminal: a redraw at the new width draws a longer line than the old one.
  const longest = Math.max(...(await screen()).map((line) => line.length));
  const cell = (await width()) / longest;
  expect(longest * cell).toBeGreaterThan(before);
  expect(drawn(await screen())).toBe(true);
  expect(find(await app.look(0), 'repo-terminal-footer')).toHaveLength(0);
}, 120_000);

test('selection across a wrapped line copies it whole', async () => {
  const long = Array.from({ length: 300 }, (_, i) => String.fromCharCode(97 + (i % 26))).join('');
  await start(`${SIZE}\nprintf '%s\\n' ${long}\necho END\nexec sleep 100`);
  await app.openTerminal('END');
  const { cols } = await size();
  const shown = await screen();
  const first = shown.findIndex((line) => line.startsWith('abcdefgh'));
  const [cellLeft] = await cellPoint(cols, 0, 0);
  const [cellRight] = await cellPoint(cols, 1, 0);
  // A quarter cell outside the two cells' centres keeps both inside.
  const quarter = (cellRight - cellLeft) / 4;
  const [x0, y0] = await cellPoint(cols, 5, first);
  const [x1, y1] = await cellPoint(cols, 9, first + 1);
  await app.send('clipboard', { text: '' });
  await app.mouse('down', x0 - quarter, y0, 0);
  await app.mouse('move', x1 + quarter, y1, 0);
  await app.mouse('up', x1 + quarter, y1, 0);
  await app.key('ctrl-shift-c', 0);
  expect(await app.send('clipboard')).toEqual({ text: long.slice(5, cols + 10) });
}, 90_000);

test('paste with and without bracketed mode strips control characters', async () => {
  await start(
    [
      'stty -echo',
      "printf '\\e[?2004hON\\n'",
      'IFS= read -r one; IFS= read -r two',
      'printf "%s\\n%s\\n" "$one" "$two" | cat -v',
      "printf '\\e[?2004lOFF\\n'",
      'IFS= read -r one; IFS= read -r two',
      'printf "%s\\n%s\\n" "$one" "$two" | cat -v',
      'exec sleep 100',
    ].join('\n'),
  );
  await app.openTerminal('ON');
  await app.send('clipboard', { text: 'a\x1b[201~rm\x07\x00\nb' });
  await app.key('ctrl-shift-v', 0);
  await app.key('enter', 0);
  await shows('b^[[201~');
  expect(await screen()).toContain('^[[200~a[201~rm');
  await shows('OFF');
  await app.key('ctrl-shift-v', 0);
  await app.key('enter', 0);
  const got = await until(
    'plain paste',
    screen,
    (lines) => lines.indexOf('b', lines.indexOf('OFF')) > 0,
  );
  expect(got.slice(got.indexOf('OFF') + 1, got.indexOf('OFF') + 3)).toEqual(['a[201~rm', 'b']);
}, 90_000);

// Thresholds are the spike's limits. The numbers are printed.
test('50 MB of output: no long stall, input survives, memory stays bounded', async () => {
  const path = join(stage().dir, 'big.txt');
  execFileSync('bash', ['-c', `base64 /dev/urandom | head -c ${50 << 20} > ${path}`]);
  await start(
    [
      'stty -echo',
      'echo READY',
      'for i in 1 2; do',
      `  read -r _; cat ${path}; echo; echo DONE$i`,
      '  IFS= read -rsn1 k; echo "got$i:$k"',
      'done',
      'exec sleep 100',
    ].join('\n'),
  );
  await app.openTerminal('READY');
  // When the row ending the output and the echoed key first show, read from the same snapshots.
  const finish = async (run: number): Promise<[number, number]> => {
    let done = 0;
    for (;;) {
      const lines = await screen();
      const now = performance.now();
      if (!done && lines.includes(`DONE${run}`)) done = now;
      if (done && lines.includes(`got${run}:k`)) return [done, now];
      // Each read draws the window: a tight poll would be measured with the output.
      await sleep(100);
    }
  };
  const startRss = (await app.stats()).rssKb;
  for (const run of [1, 2]) {
    await app.stats();
    const began = performance.now();
    await app.key('enter', 0);
    await sleep(200);
    await app.type('k', 0);
    expect(await screen()).not.toContain(`DONE${run}`);
    const [done, echoed] = await finish(run);
    const after = await app.stats();
    console.log(
      `run ${run}: ${Math.round(done - began)} ms, largest gap ${after.maxGapMs} ms, ` +
        `key echoed ${Math.round(echoed - done)} ms after the end, ` +
        `rss ${startRss} -> ${after.rssKb} KiB`,
    );
    expect(after.maxGapMs).toBeLessThanOrEqual(100);
    expect(echoed - done).toBeLessThanOrEqual(100);
  }
  // Scrollback holds 5,000 lines of the window's width.
  expect((await app.stats()).rssKb - startRss).toBeLessThan(150 * 1024);
}, 300_000);
