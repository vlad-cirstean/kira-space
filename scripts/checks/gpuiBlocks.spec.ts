import { describe, expect, test } from 'bun:test';
import { blockSites } from './gpuiBlocks';
import { type Exception, exceptions } from './gpuiExceptions';
import { type Crate, sourceFile } from './gpuiSource';

const crate = (files: Record<string, string>, name = 'kira-x', layer = 'slice'): Crate => ({
  name,
  layer,
  files: Object.entries(files).map(([path, text]) =>
    sourceFile(`crates/${name}/src/${path}`, text),
  ),
});
const kinds = (files: Record<string, string>, list: readonly Exception[] = []) =>
  blockSites([crate(files)], exceptions(list))
    .map((s) => s.kind)
    .sort();
const one = (text: string) => kinds({ 'view.rs': text });

const IMPORT = 'use kira_core::view::dialog_host::framed;\n';

describe('gpui block guard', () => {
  test.each<[string, string, string[]]>([
    [
      'an aliased library control',
      'use gpui_component::checkbox::Checkbox as Box;\nfn a() {}',
      ['library'],
    ],
    ['an inline library path', 'fn a() { gpui_component::radio::Radio::new(1); }', ['library']],
    [
      'the types a screen holds',
      'use gpui_component::input::{InputEvent, InputState};\nfn a() { gpui_component::IndexPath::default(); }',
      [],
    ],
    [
      'two presses in one function',
      'fn a() { x.on_click(f); y.on_click(g); }',
      ['hand-press', 'hand-press'],
    ],
    [
      'a press that only stops propagation',
      'fn a() { x.on_click(|_, _, cx| cx.stop_propagation()); }',
      [],
    ],
    [
      'a left press that only stops propagation',
      'fn a() { x.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()); }',
      [],
    ],
    [
      'look added to a pressable one statement later',
      'fn a() { let row = pressable(id, &focus, false, None); let row = row.bg(c); }',
      ['hand-press'],
    ],
    [
      'a hover, a cursor and a role by hand',
      'fn a() { x.hover(|s| s.bg(c)).group_hover(g.clone(), move |s| s.bg(c)).cursor_pointer().role(Role::Button); }',
      ['hand-cursor', 'hand-role', 'hand-state', 'hand-state'],
    ],
    ['a mark that records a role', 'fn a() { mark("x", b).role(Role::Button, name); }', []],
    ['methods that share a state name', 'fn a() { s.active(cx); h.focus(window, cx); }', []],
    [
      'a library list',
      'use gpui::{list, uniform_list};\nfn a() { list(s); uniform_list(id); }',
      ['raw-list', 'raw-list'],
    ],
    ['a local list', 'fn a() { let list = |x| x; list(1); deferred(2); }', []],
    [
      'a listener for an outside press and a hover card of its own',
      'fn a() { x.on_mouse_down_out(f).hoverable_tooltip(g); }',
      ['hand-overlay', 'hand-overlay'],
    ],
    ['a local deferred', 'fn deferred() {}\nfn a() { deferred(); }', []],
    [
      'an anchored layer',
      'use gpui::{anchored, deferred};\nfn a() { deferred(anchored()); }',
      ['hand-overlay', 'hand-overlay'],
    ],
    ['a key in a const', 'const UP: &str = "up";', ['key-const']],
    [
      'error words by path',
      'fn a() { note(kira_ui::controls::Tone::Error, x); y.text_color(colours::ERROR.hsla()); }',
      ['error-words', 'error-words'],
    ],
    [
      'loading words in quiet text',
      'fn a() { row.child(muted(t(cx, c::STATS_LOADING, &[]))); }',
      ['loading-words'],
    ],
    [
      'loading words in the inline state',
      'fn a() { row.child(inline_state(k).child(text(t(cx, c::STATS_LOADING, &[])))); }',
      [],
    ],
    [
      'a label set by hand over a control',
      'fn a() { col.child(muted("Name")).child(form_input("n", &s)); }',
      ['hand-label'],
    ],
    [
      'a label beside a wrapped control held in a let',
      'fn a() { let input = secret_input("v", &s); row.child(text("k")).child(grow().child(input)); }',
      ['hand-label'],
    ],
    [
      'a field, and a helper that labels itself',
      'fn a() { field("n").child(form_input("n", &s)); col.child(hint("h")).child(headed("x", form_input("y", &s))); }',
      [],
    ],
  ])('%s', (_, text, want) => {
    expect(one(text)).toEqual(want);
  });

  const submit = 'fn ok(&self, cx: &App) -> Submits { submits(framed("b", t, cx), f, cx) }';
  test('judges each dialog of a file by itself', () => {
    expect(
      one(`${IMPORT}impl V {
             fn with(&self, cx: &App) -> AnyElement { submits(framed("a", t, cx).body(field("n")), f, cx) }
             fn without(&self, cx: &App) -> AnyElement { framed("b", t, cx).body(field("n")) }
           }`),
    ).toEqual(['form-submit']);
  });

  test('reads a config pane frame as a dialog', () => {
    expect(
      one(`${IMPORT}impl V {
             fn pane(&self, cx: &App) -> AnyElement { config_pane::frame(ids, t, cx).body(field("n")) }
           }`),
    ).toEqual(['form-submit']);
  });

  test('follows fields into other files', () => {
    expect(
      kinds({
        'view.rs': `${IMPORT}fn open(cx: &App) -> AnyElement { framed("a", t, cx).body(form::body()) }`,
        'form.rs': 'pub fn body() -> Div { div().child(field("n")) }',
      }),
    ).toEqual(['form-submit']);
  });

  test('judges a helper that returns the dialog at its caller, through a method too', () => {
    expect(
      one(`${IMPORT}impl V {
             fn frame(&self, cx: &App) -> Dialog { framed("a", t, cx) }
             fn chorded_one(&self, shell: Dialog) -> AnyElement { submits(shell, f, cx) }
             fn render(&self, cx: &App) -> AnyElement { self.chorded_one(self.frame(cx).body(field("n"))) }
           }`),
    ).toEqual([]);
    expect(
      one(`${IMPORT}impl V {
             fn frame(&self, cx: &App) -> Dialog { framed("a", t, cx) }
             fn render(&self, cx: &App) -> AnyElement { self.frame(cx).body(field("n")) }
             ${submit}
           }`),
    ).toEqual(['form-submit']);
  });

  test('flags a hand primary button of a form, and primary_button where the dialog submits', () => {
    expect(
      one(`${IMPORT}fn open(cx: &App) -> AnyElement {
             submits(framed("a", t, cx).body(field("n")).footer(primary_button("s", l, t)), f, cx)
           }`),
    ).toEqual(['hand-submit']);
    expect(
      one(`fn add(at: Point) -> AnyElement {
             point_popover("p", at).draft(Draft::Kept).child(field("n")).child(action_button("s").variant(ButtonVariant::DialogPrimary))
           }`),
    ).toEqual(['hand-submit']);
  });

  test('flags a control outside field in a popover, a wrapper closure left out', () => {
    expect(
      one(
        'fn add(at: Point) { point_popover("p", at).draft(Draft::Kept).child(form_input("n", &s)); }',
      ),
    ).toEqual(['bare-control']);
    expect(
      one(`fn add(at: Point) {
             let labelled = |l| field(l);
             point_popover("p", at).draft(Draft::Kept).child(labelled("n").child(form_input("n", &s)));
             let tags = tags_input("t", v, form_input("x", &s));
             point_popover("q", at).draft(Draft::Kept).child(labelled("t").child(tags));
           }`),
    ).toEqual([]);
  });

  test('wants a popover with a form control to say what its dismissal does', () => {
    expect(one('fn add(at: Point) { point_popover("p", at).child(field("n")); }')).toEqual([
      'draft-popover',
    ]);
    expect(
      one('fn add(at: Point) { point_popover("p", at).draft(Draft::None).child(field("n")); }'),
    ).toEqual([]);
    expect(one('fn add(at: Point) { point_popover("p", at).child(text("n")); }')).toEqual([]);
  });

  test('reads a child added later to a field held in a let', () => {
    expect(
      one(
        'fn add(at: Point) { let mut b = field("n"); b = b.child(form_input("n", &s)); point_popover("p", at).draft(Draft::Kept).child(b); }',
      ),
    ).toEqual([]);
  });

  test('judges the layering of a widget crate, outside the float base', () => {
    const text =
      'use gpui::deferred;\nfn a() { deferred(x.floating_surface()); priority(Z_MENU); }';
    const found = (name: string, path: string) =>
      blockSites([crate({ [path]: text }, name, 'widgets')], exceptions([])).map((s) => s.kind);
    expect(found('kira-ui', 'overlay/menu.rs')).toEqual(['hand-overlay', 'hand-overlay']);
    expect(found('kira-ui', 'overlay/float.rs')).toEqual([]);
    expect(found('kira-grid', 'view.rs')).toEqual(['hand-overlay', 'hand-overlay']);
    expect(
      blockSites(
        [
          crate(
            { 'view.rs': 'use gpui_component::popover::Popover;\nfn a() {}' },
            'kira-ui',
            'widgets',
          ),
        ],
        exceptions([]),
      ).map((s) => s.kind),
    ).toEqual(['library']);
  });

  test('takes a named exception out, and reports one that matches nothing', () => {
    const list = [
      { id: 'hand-press', at: 'kira-x/src/view.rs#drag', why: 'a drag' },
      { id: 'hand-press', at: 'kira-x/src/view.rs#gone', why: 'gone' },
    ];
    const except = exceptions(list);
    const sites = blockSites(
      [crate({ 'view.rs': 'fn drag() { x.on_click(f); }\nfn row() { y.on_click(g); }' })],
      except,
    );
    expect(sites.map((s) => s.line)).toEqual([2]);
    expect(except.stale(() => true)).toEqual(['hand-press kira-x/src/view.rs#gone']);
  });
});

describe('a widget crate', () => {
  const widget = (files: Record<string, string>) =>
    blockSites([crate(files, 'kira-ui', 'widget')], exceptions([]))
      .map((s) => s.kind)
      .sort();

  test('counts a press or hover wired on an element, not its bases', () => {
    expect(widget({ 'a.rs': 'fn a() { pressable(id); x.on_click(f).hover(|s| s); }' })).toEqual([
      'hand-press',
      'hand-state',
    ]);
    expect(widget({ 'controls/press.rs': 'fn a() { x.on_click(f).cursor_pointer(); }' })).toEqual(
      [],
    );
  });
});
