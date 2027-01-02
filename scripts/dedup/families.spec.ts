import { describe, expect, test } from 'bun:test';
import { extractUnits, matchFamilies } from './families';

const found = (file: string, src: string) =>
  matchFamilies(extractUnits(file, src)).map((m) => `${m.family}:${m.unit.name}`);

describe('Rust units', () => {
  test('functions and methods end at their own brace; the test module is skipped', () => {
    const src = [
      'impl A {',
      '    pub(crate) async fn one(&self) {',
      '        go();',
      '    }',
      '}',
      'fn two() {}',
      '#[cfg(test)]',
      'mod tests {',
      '    fn helper() {}',
      '}',
    ].join('\n');
    expect(extractUnits('a.rs', src).map((u) => [u.name, u.start, u.end])).toEqual([
      ['one', 2, 4],
      ['two', 6, 6],
    ]);
  });

  test('an out-of-line test module hides nothing after it', () => {
    const src = ['#[cfg(test)]', 'mod tests;', 'fn one() {}'].join('\n');
    expect(extractUnits('a.rs', src).map((u) => u.name)).toEqual(['one']);
  });
});

describe('Rust backend families', () => {
  const service = 'apps/kira-space-gpui/crates/kira-svc-git/src/lib.rs';
  const runtime = 'apps/kira-space-gpui/crates/kira-service/src/runtime.rs';

  test('a task starts in the runtime only', () => {
    for (const call of ['tokio::spawn(f)', 'tokio::task::spawn_blocking(f)', 'Runtime::new()']) {
      const src = `fn go() {\n    ${call};\n}`;
      expect(found(service, src)).toEqual(['backend-task:go']);
      expect(found(runtime, src)).toEqual([]);
    }
    expect(found(service, 'fn go() {\n    ctx.spawn("x", f);\n}')).toEqual([]);
  });

  test('a crate built on the base starts no thread or task by its plain name', () => {
    const base = 'apps/kira-space-gpui/crates/kira-service/src/stream.rs';
    for (const call of ['thread::spawn(f)', 'task::spawn(f)', 'JoinSet::new()']) {
      const src = `fn go() {\n    ${call};\n}`;
      expect(found(base, src)).toEqual(['backend-thread:go']);
      expect(found(service, src)).toEqual(['backend-thread:go']);
      expect(found(runtime, src)).toEqual([]);
      expect(found('apps/kira-space-gpui/crates/kira-app/src/host.rs', src)).toEqual([]);
    }
  });

  test('only the screen side is held to one settings writer', () => {
    const src = 'fn go() {\n    call(bridge::SETTINGS_SERVICE_SET);\n}';
    expect(found(service, src)).toEqual([]);
    expect(found('apps/kira-space-gpui/crates/kira-app/src/host.rs', src)).toEqual([
      'gpui-settings-write:go',
    ]);
  });

  test('gh and az are located by the code host crate only', () => {
    const src = 'fn go() {\n    PathLocator::new("gh", homebrew_paths("gh"));\n}';
    expect(found(service, src)).toEqual(['code-host-cli:go']);
    expect(found('apps/kira-space-gpui/crates/kira-svc-githost/src/lib.rs', src)).toEqual([]);
  });

  test('a service builds no wire error and no event', () => {
    const error = 'fn go() {\n    send(WireError {\n        code,\n    });\n}';
    const event = 'fn go() {\n    send(Event {\n        channel,\n    });\n}';
    expect(found(service, error)).toEqual(['error-map:go']);
    expect(found(service, event)).toEqual(['event-bus:go']);
    for (const file of [runtime, 'apps/kira-space-gpui/crates/kira-app/src/host.rs']) {
      expect(found(file, error)).toEqual([]);
      expect(found(file, event)).toEqual([]);
    }
    expect(found(service, 'fn go() -> WireError {\n    closing()\n}')).toEqual([]);
  });
});

test('a git output format is spelled in the porcelain crate only', () => {
  const service = 'apps/kira-space-gpui/crates/kira-svc-git/src/lib.rs';
  const parsers = 'apps/kira-space-gpui/crates/kira-git-porcelain/src/status.rs';
  for (const arg of ['--porcelain=v2', '--format=%H', 'for-each-ref', '--name-status']) {
    const src = `fn go() {\n    run(["${arg}"]);\n}`;
    expect(found(service, src)).toEqual(['git-output:go']);
    expect(found(parsers, src)).toEqual([]);
  }
  expect(found(service, 'fn go() {\n    run(["rev-parse"]);\n}')).toEqual([]);
});

describe('Rust families', () => {
  const rows: [string, string, string[]][] = [
    [
      'a.rs',
      'fn go() {\n    cx.write_to_clipboard(item);\n    announce(said, cx);\n}',
      ['gpui-copy-announce:go'],
    ],
    ['a.rs', 'fn go() {\n    announce::copy(text, said, cx);\n}', []],
    ['a.rs', 'fn go() {\n    this.copied = true;\n}', ['gpui-copy-state:go']],
    ['a.rs', 'fn go() {\n    copied.update(cx, Copied::show);\n}', []],
    ['a.rs', 'fn go() {\n    open(Launch { cols: 80, rows: 24 });\n}', ['gpui-start-size:go']],
    ['a.rs', 'fn go() {\n    store.adopt(entry, START_SIZE);\n}', ['gpui-terminal-claim:go']],
    [
      'a.rs',
      'fn save() {\n    cx.spawn(async move |this, _| this.saving = false);\n}',
      ['gpui-hand-pending:save'],
    ],
    ['a.rs', 'fn reset() {\n    this.saving = false;\n}', []],
    [
      'a.rs',
      'fn boxed() {\n    div().p_2().rounded_sm().border_1().child(x);\n}',
      ['gpui-card:boxed'],
    ],
    ['a.rs', 'fn apart() {\n    div().p_2().child(div().rounded_sm().border_1());\n}', []],
    [
      'a.rs',
      'fn heads() {\n    div().bg(colours::BG_ELEVATED.hsla()).child(head(a));\n}',
      ['gpui-table-head-fn:heads'],
    ],
    ['a.rs', 'fn go() {\n    Command::new("git").spawn();\n}', ['spawn:go', 'git-run:go']],
    ['a.rs', 'fn go() {\n    runner.start("git");\n}', []],
    ['crates/kira-backend/src/sidecar.rs', 'fn go() {\n    Command::new(path);\n}', []],
    [
      'a.rs',
      'fn typed(&mut self, cx: &mut Context<Self>) {\n    self.wait = Some(cx.spawn(async move |_, cx| {\n        cx.background_executor().timer(DELAY).await;\n    }));\n}',
      ['debounce:typed'],
    ],
    ['a.rs', 'fn settle(cx: &mut App) {\n    cx.background_executor().timer(DELAY);\n}', []],
    ['a.rs', 'fn lru_get(k: u32) {}', ['cache:lru_get']],
    ['a.rs', 'fn keep() {\n    let order = LruCache::unbounded();\n}', ['byte-lru:keep']],
    [
      'crates/kira-base/src/byte_lru.rs',
      'fn keep() {\n    let order = LruCache::unbounded();\n}',
      [],
    ],
    ['a.rs', 'fn get() {\n    let m: Mutex<HashMap<u32, u32>> = seen();\n}', ['cache:get']],
    ['a.rs', 'fn get() {\n    let m: HashMap<u32, u32> = seen();\n}', []],
    ['a.rs', 'fn next_id() -> u64 {\n    0\n}', ['id-gen:next_id']],
    ['a.rs', 'fn client() {\n    reqwest::Client::new();\n}', ['http-client:client']],
    ['a.rs', 'fn head() {\n    check("# kira-release-index 1");\n}', ['release-index:head']],
    ['a.rs', 'fn usage() {\n    libc::proc_pid_rusage(pid, 2, out);\n}', ['os-call:usage']],
    ['a.rs', 'fn opener() {\n    NSWorkspace::sharedWorkspace();\n}', ['os-file-types:opener']],
    ['a.rs', 'fn pick() {\n    host.dialog_open_file(args);\n}', ['backend-dialog:pick']],
    ['crates/kira-x/src/dialogs.rs', 'fn pick() {\n    host.dialog_open_file(args);\n}', []],
    ['a.rs', 'fn identity() -> u64 {\n    0\n}', []],
    ['a.rs', 'fn read_uvarint() {}', ['frame-prefix:read_uvarint']],
    ['a.rs', 'fn hit() {\n    name.to_lowercase().contains(&q);\n}', ['filter-match:hit']],
    ['a.rs', 'fn hit() {\n    name.to_lowercase().contains("json");\n}', []],
    ['a.rs', "fn leaf() {\n    p.rsplit('/')\n        .next();\n}", ['base-name:leaf']],
    ['a.rs', "fn parent() {\n    p.rsplit('/').nth(1);\n}", []],
    [
      'a.rs',
      'fn walk(k: &Keystroke) {\n    let down = k.key == "down";\n}',
      ['gpui-list-key-arms:walk'],
    ],
    ['a.rs', 'fn side() -> &str {\n    "end"\n}', []],
    [
      'a.rs',
      'fn send(e: &Event) {\n    if e.modifiers.control && key == "enter" {}\n}',
      ['gpui-submit-chord:send'],
    ],
    [
      'crates/kira-core/src/view/chord.rs',
      'fn send(e: &Event) {\n    if e.modifiers.control && key == "enter" {}\n}',
      [],
    ],
    [
      'crates/kira-core/src/view/other.rs',
      'fn ask() {\n    dialog("a");\n}',
      ['gpui-raw-dialog:ask'],
    ],
    ['crates/kira-ade/src/a.rs', 'fn go() {\n    el.on_click(f);\n}', []],
    ['crates/kira-editor/src/a.rs', 'fn go() {\n    el.on_click(f);\n}', ['gpui-hand-press:go']],
    ['crates/kira-x/src/a.rs', 'fn go() {\n    row.role(Role::TabList);\n}', ['gpui-hand-tabs:go']],
    ['crates/kira-ui/src/panel/a.rs', 'fn go() {\n    row.role(Role::TabList);\n}', []],
    ['a.rs', 'fn db() {\n    Connection::open(path);\n}', ['sqlite-open:db']],
    ['crates/kira-svc-store/src/a.rs', 'fn db() {\n    Connection::open(path);\n}', []],
    [
      'crates/kira-svc-tabs/src/a.rs',
      'fn rows() {\n    tx.execute("DELETE FROM tabs", []);\n}',
      ['sql-text:rows'],
    ],
    [
      'crates/kira-svc-tabs/src/sql.rs',
      'fn rows() {\n    tx.execute("DELETE FROM tabs", []);\n}',
      [],
    ],
    [
      'crates/kira-svc-tabs/src/a.rs',
      'fn seal() {\n    Aes256Gcm::new_from_slice(key);\n}',
      ['cipher:seal'],
    ],
    ['crates/kira-svc-secrets/src/a.rs', 'fn seal() {\n    Aes256Gcm::new_from_slice(key);\n}', []],
    ['a.rs', 'fn prefix() {\n    value >>= 7;\n}', ['frame-prefix:prefix']],
    ['a.rs', 'fn prefix() {\n    let n = uvarint::read(from);\n}', []],
    ['crates/kira-base/src/uvarint.rs', 'fn prefix() {\n    value >>= 7;\n}', []],
    [
      'crates/kira-x/src/a.rs',
      'fn go() {\n    notify::recommended_watcher(f);\n}',
      ['file-watch:go'],
    ],
    [
      'crates/kira-files/src/watch/source.rs',
      'fn go() {\n    notify::recommended_watcher(f);\n}',
      [],
    ],
    [
      'crates/kira-x/src/a.rs',
      'fn go() {\n    granit_parser::Parser::new_from_str(t);\n}',
      ['yaml-edit:go'],
    ],
    [
      'crates/kira-config/src/yaml/tree.rs',
      'fn go() {\n    granit_parser::Parser::new_from_str(t);\n}',
      [],
    ],
    [
      'crates/kira-x/src/a.rs',
      'fn go() {\n    let out = edit_yaml(t, &e)?;\n    folder.save(f, h, out);\n}',
      ['config-edit:go'],
    ],
    [
      'crates/kira-config/src/folder.rs',
      'fn go() {\n    let out = edit_yaml(t, &e)?;\n    self.save(f, h, out);\n}',
      [],
    ],
    ['a.go', 'func f() {\n\tbinary.PutUvarint(b, 1)\n}', ['frame-prefix:f']],
    ['internal/lenframe/x.go', 'func f() {\n\tbinary.PutUvarint(b, 1)\n}', []],
  ];
  for (const [file, src, want] of rows) {
    test(`${file}: ${src.split('\n')[0]} ${want.join()}`, () => {
      expect(found(file, src)).toEqual(want);
    });
  }
});

test('a wall-clock drain cut is hand-rolled; a plain read deadline is not', () => {
  const cut = 'func drain() {\n\t_ = r.SetReadDeadline(time.Now().Add(stderrDrain))\n}';
  expect(found('a.go', cut)).toEqual(['exit-drain:drain']);
  const hello = 'func hello() {\n\t_ = c.SetReadDeadline(time.Now().Add(helloTimeout))\n}';
  expect(found('a.go', hello)).toEqual([]);
});
