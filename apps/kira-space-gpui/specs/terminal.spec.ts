// The terminal of the real app against real programs on a private X display: a PTY of the real
// backend, keys and clicks through X. Needs vim, less, tmux, Xvfb, openbox and Go; the `claude`
// case runs with an empty HOME, sends no prompt and reaches no Anthropic service. File links are
// the web specs' (`apps/kira-space/tests/ui/terminal-file-links.spec.ts`).

import { describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { type App, find, type Node, rows, sleep, textOf, until, useStage } from './desktop';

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
  // How far one notch scrolls is the system's; one down and two up end as far above as it was
  // below.
  const [x, y] = await cellPoint(cols, 10, 5);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: 40 });
  const down = await until('wheel down', topLine, (line) => line > 300);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: -80 });
  await until('wheel up', topLine, (line) => line === 600 - down);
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
  // Its box spans the terminal: told the new size, it draws a longer line than before.
  const longest = (shown: string[]) => Math.max(...shown.map((line) => line.length));
  const before = longest(await screen());
  await app.send('resize', { window: 0, width: 1500, height: 900 });
  await until('a redraw at the new width', screen, (shown) => longest(shown) > before);
  expect(drawn(await screen())).toBe(true);
  expect(find(await app.look(0), 'repo-terminal-footer')).toHaveLength(0);
}, 120_000);

test('colours, styles, wide characters and box drawing', async () => {
  const lines = [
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
  const body = lines.map((line) => `printf '${line}\\e[0m\\n'`).join('\n');
  await start(`${SIZE}\nprintf '\\e[2J\\e[H\\e[?25l'\n${body}\nexec sleep 100`);
  await app.openTerminal('└──┴──┘');
  const marks = await gridRows();
  const attr = (row: number, name: string) => marks[row]?.attrs?.[`data-${name}`];

  expect([0, 1, 2, 3].map((row) => attr(row, 'color'))).toEqual([
    '#cc0000',
    '#ef2929',
    '#ff8700',
    '#0ac878',
  ]);
  expect(attr(4, 'bold')).toBe('true');
  expect(attr(5, 'italic')).toBe('true');
  expect(attr(6, 'underline')).toBe('true');
  // Inverse paints the default foreground behind.
  expect(attr(7, 'background')).toBe(attr(10, 'color'));
  expect([attr(8, 'background'), attr(9, 'background')]).toEqual(['#cc0000', '#0000ff']);
  expect([attr(10, 'wide'), attr(11, 'wide')]).toEqual(['0,2', '0']);
  const shown = await screen();
  expect(shown[10]).toBe('世界A wide');
  expect(shown.slice(12, 15)).toEqual(['┌──┬──┐', '│  │  │', '└──┴──┘']);
}, 90_000);

test('scrollback holds 5,000 lines, and a line reflows narrow and back', async () => {
  const long = Array.from({ length: 300 }, (_, i) => String.fromCharCode(97 + (i % 26))).join('');
  await start(`${SIZE}\nseq 1 6000\nprintf '%s\\n' ${long}\necho END\nexec sleep 100`);
  await app.openTerminal('END');
  const { rows: height, cols } = await size();
  const [x, y] = await cellPoint(cols, 0, 0);
  // 6000 numbers, the wrapped rows, `END` and the cursor's line, less what is kept.
  const total = 6000 + Math.ceil(long.length / cols) + 2;
  const oldest = String(total - 5000 - height + 1);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: -80_000 });
  await until('the oldest line kept', screen, (shown) => shown[0] === oldest, 60_000);
  await app.send('wheel', { window: 0, x, y, dx: 0, dy: 80_000 });
  await until('the bottom', screen, (shown) => shown.includes('END'), 60_000);

  const head = async () => (await screen()).find((line) => line.startsWith('abcdefgh')) ?? '';
  expect(await head()).toBe(long.slice(0, cols));
  const open = app.windows.find((window) => window.n === 0);
  if (!open) throw new Error('no window');
  await app.send('resize', { window: 0, width: 1024, height: 640 });
  await until('a shorter first row', head, (line) => line !== '' && line.length < cols);
  expect(await screen()).toContain('END');
  await app.send('resize', { window: 0, width: open.bounds.w, height: open.bounds.h });
  await until('the first row as before', head, (line) => line === long.slice(0, cols));
}, 180_000);

test('the pointer over a web link names where it goes, OSC 8 or plain', async () => {
  await start(
    [
      SIZE,
      "printf '\\e[2J\\e[H'",
      "printf '\\e]8;;https://example.com/osc\\e\\\\LINKTEXT\\e]8;;\\e\\\\\\n'",
      "echo 'see https://example.org/path?q=1.'",
      'exec sleep 100',
    ].join('\n'),
  );
  await app.openTerminal('see https');
  const { cols } = await size();
  const hint = async (column: number, row: number) => {
    const [x, y] = await cellPoint(cols, column, row);
    await app.mouse('move', x, y, 0);
    return until(
      'a link hint',
      async () =>
        find(await app.look(0), 'terminal-link-hint')
          .map(textOf)
          .join(''),
      (text) => text.includes('https://'),
    );
  };
  expect(await hint(2, 0)).toContain('https://example.com/osc');
  // The full stop after it is not part of the link.
  expect(await hint(10, 1)).toContain('https://example.org/path?q=1');
  expect(await hint(10, 1)).not.toContain('q=1.');
}, 90_000);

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

test('keystrokes typed one by one reach the shell in order while it writes', async () => {
  await start(
    [
      'stty -echo',
      'echo READY',
      '(while :; do echo noise; sleep 0.01; done) &',
      'while IFS= read -r line; do echo "got:$line"; done',
    ].join('\n'),
  );
  await app.openTerminal('READY');
  // No digit or letter repeats next to itself, so a swap of neighbours shows.
  const typed = 'echo kira-$((1+1)) abcdefghijklmnopqrstuvwxyz 0123456789';
  await app.line(typed, 0);
  await shows(`got:${typed}`);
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
        `busy ${after.maxBusyMs} ms, software GPU ${after.softwareGpu}, ` +
        `key echoed ${Math.round(echoed - done)} ms after the end, ` +
        `rss ${startRss} -> ${after.rssKb} KiB`,
    );
    // A software GPU rasterizes on the CPU and holds the main thread in the frame's submit, so
    // only there the gap gets room for that; CPU the app burns itself keeps the 100 ms.
    expect(after.maxGapMs).toBeLessThanOrEqual(after.softwareGpu ? 150 : 100);
    expect(after.maxBusyMs).toBeLessThanOrEqual(100);
    expect(echoed - done).toBeLessThanOrEqual(100);
  }
  // Scrollback holds 5,000 lines of the window's width.
  expect((await app.stats()).rssKb - startRss).toBeLessThan(150 * 1024);
}, 300_000);
