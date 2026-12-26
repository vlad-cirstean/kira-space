import { describe, expect, test } from 'bun:test';
import { crateShare, floorExcess, sharedExports } from './gpuiShare';
import { type Crate, sourceFile } from './gpuiSource';
import { lengthTokens, metricKey, ownLook, styleSites } from './gpuiStyle';

const crate = (name: string, layer: string, text: string, path = 'view.rs'): Crate => ({
  name,
  layer,
  files: [sourceFile(`crates/${name}/src/${path}`, text)],
});
const keys = (...crates: Crate[]) => styleSites(crates).map(metricKey).sort();
const screen = (text: string) => keys(crate('kira-x', 'slice', text));

describe('gpui style guard', () => {
  test.each<[string, string, string]>([
    ['a raw length', 'fn a() { div().w(px(6.)); }', 'px/kira-x'],
    ['a raw rem', 'fn a() { x(rems(1.5)); }', 'px/kira-x'],
    ['a length constant', 'const W: f32 = 4. * 2.;\nfn a() { div().w(px(W)); }', 'const/kira-x'],
    ['a numeric step', 'fn a() { div().gap_1p5(); }', 'step/kira-x'],
    ['a typed font', 'fn a() { div().font_family("Mono"); }', 'font/kira-x'],
    ['a bare number to a setter', 'fn a() { icon("x").size(13.); }', 'num/kira-x'],
    ['a bare component width', 'fn a() { popover().width(480.0); }', 'num/kira-x'],
    ['a whole number to a setter', 'fn a() { popover().width(480); }', 'num/kira-x'],
    ['a number in a length expression', 'fn a() { div().w(px(2.0 * T + 6.0)); }', 'num/kira-x'],
    ['a number moved into a let', 'fn a() { let w = 240.0; div().w(px(w)); }', 'num/kira-x'],
    [
      'a tuple constant',
      'const R: (f32, f32) = (200., 400.);\nfn a() { div().w(px(R.0)); }',
      'num/kira-x',
    ],
    [
      'a constant only a setter reads',
      'const S: f32 = 13.;\nfn a() { popover().width(S); }',
      'num/kira-x',
    ],
    ['a radius preset', 'fn a() { div().rounded_sm(); }', 'preset/kira-x'],
    ['a border preset', 'fn a() { div().border_b_2(); }', 'preset/kira-x'],
    ['a shadow preset', 'fn a() { div().shadow_md(); }', 'preset/kira-x'],
    ['a text size preset', 'fn a() { div().text_xs(); }', 'preset/kira-x'],
    ['a weight preset', 'fn a() { div().font_weight(FontWeight::BOLD); }', 'preset/kira-x'],
    ['a typed weight', 'fn a() { x(Font { weight: 500, ..f }); }', 'weight/kira-x'],
    ['a weight built from a number', 'fn a() { x(FontWeight(600.)); }', 'weight/kira-x'],
    ['a full radius', 'fn a() { div().rounded_full(); }', 'shape/kira-x'],
    ['a one pixel height', 'fn a() { div().h_px(); }', 'shape/kira-x'],
    ['a raw colour', 'fn a() { div().bg(hsla(0., 0., 0., a)); }', 'colour/kira-x'],
    ['a hex colour', 'fn a() { x(rgb(0xff0000)); }', 'colour/kira-x'],
    ['a hex string', 'fn a() { x("#fff"); }', 'colour/kira-x'],
    ['a typed alpha', 'fn a() { tint(colours::ACCENT, 0.5); }', 'alpha/kira-x'],
    ['a size passed indirectly', 'fn a() { spinner(13.0); }', 'literal/kira-x'],
    [
      'the theme font',
      'fn a() { div().font_family(cx.theme().mono_font_family.clone()); }',
      'mono/kira-x',
    ],
  ])('counts %s', (_, text, key) => {
    expect(screen(text)).toEqual([key]);
  });

  test('flags a restyled component outside kira-ui', () => {
    const ui = crate('kira-ui', 'ui', 'pub fn badge() -> impl IntoElement {}');
    const view = crate(
      'kira-x',
      'slice',
      `fn a() {
         badge().bg(c);
         badge().when(on, |b| b.rounded(r));
         badge().active(on).font_data().child(div().bg(c)).on_click(|_, _, cx| cx.bg(c));
       }`,
    );
    expect(keys(ui, view)).toEqual(['override/kira-x', 'override/kira-x']);
    expect(crateShare(view, sharedExports([ui, view]))).toEqual({ shared: 1, layout: 0, own: 3 });
  });

  test('skips arithmetic, and numbers that reach no style', () => {
    const text = `
      fn a(w: f32, depth: usize) {
        let wait = 3.5;
        let h = w / 2.0;
        let share = w.clamp(0.0, 100.0);
        div().h(px(h)).w(px(2.0 * w)).left(px(w * 0.5)).pl(px(gap(depth + 1)));
        div().w(relative(share / 100.0)).h(relative(1.)).top(px(w / w.max(1.0)));
        sleep(wait);
      }
    `;
    // `wait` reaches no style, yet may be a size passed on.
    expect(screen(text)).toEqual(['literal/kira-x']);
  });

  test('skips zero, flex, token aliases and constants that reach no length', () => {
    const text = `
      const ROW: f32 = lengths::ROW_HEIGHT;
      const LIMIT: f32 = 40.;
      fn a() { div().w(px(0.)).min_w_0().flex_1().border_0().w_full().h(px(ROW)); LIMIT; }
    `;
    expect(screen(text)).toEqual(['literal/kira-x']);
  });

  test('follows a constant into the one that reaches a length', () => {
    const text = 'const A: f32 = 4.;\nconst B: f32 = A;\nfn a() { div().w(px(B)); }';
    expect(screen(text)).toEqual(['const/kira-x', 'const/kira-x']);
  });

  test('ignores comments, strings and test items', () => {
    const text = `
      // div().w(px(6.))
      /* /* nested */ px(7.) */
      fn a() { log("px(8.) .p_2()", r#"font_family("x") "px(9.)""#, '"'); }
      #[cfg(test)]
      mod tests {
          fn t() { div().w(px(10.)).p_2(); }
      }
    `;
    expect(screen(text)).toEqual([]);
    expect(screen('#[cfg(test)]\nfn t() { px(1.) }\nfn a() { px(2.) }')).toEqual(['px/kira-x']);
  });

  test('leaves the scale file and unscoped layers out', () => {
    const text = 'pub const W: f32 = 4.;\nfn a() { div().w(px(W)).p_2(); px(3.); }';
    expect(keys(crate('kira-ui', 'ui', text, 'scale.rs'))).toEqual([]);
    expect(keys(crate('kira-backend', 'backend', text))).toEqual([]);
  });

  test('names the token of a value', () => {
    const tokens = lengthTokens('--kira-row: 6px;\n--kira-s-3: 6px;');
    const [site] = styleSites([crate('kira-x', 'slice', 'fn a() { px(6.); }')], tokens);
    expect(site.hint).toBe('lengths::S_3 or lengths::ROW');
  });

  test('counts a token length in a screen only', () => {
    const text = 'fn a() { div().w(px(lengths::S_3)).h(px(kira_ui::tokens::lengths::BAR_H)); }';
    expect(screen(text)).toEqual(['token/kira-x', 'token/kira-x']);
    expect(keys(crate('kira-core', 'core', text))).toEqual([]);
  });

  test('rates the own look of each screen', () => {
    const ui = crate('kira-ui', 'ui', 'pub fn badge() -> impl IntoElement {}');
    const view = crate('kira-x', 'slice', 'fn a() { badge(); badge(); div().bg(c); }');
    expect([...ownLook([ui, view])].map(([name, o]) => [name, o.rate, o.sites.length])).toEqual([
      ['kira-x', 333, 1],
    ]);
  });

  test('splits screen sites into shared, layout only and own look', () => {
    const ui = crate(
      'kira-ui',
      'ui',
      'pub fn badge() -> impl IntoElement {}\npub fn row() -> Div {}',
    );
    const view = crate(
      'kira-x',
      'slice',
      `fn a() {
         badge();
         div().child(badge());
         div().flex().gap_2();
         div().flex().when(on, |d| d.bg(c));
         row().p_2();
         row().bg(c);
       }`,
    );
    expect(crateShare(view, sharedExports([ui, view]))).toEqual({ shared: 2, layout: 1, own: 2 });
  });

  test('resolves a bare name by the imports of its file, not by a method of the same name', () => {
    const ui = crate(
      'kira-ui',
      'ui',
      'pub fn badge() -> impl IntoElement {}\npub fn row() -> Div {}\npub fn grow() -> Div {}',
    );
    const view = crate(
      'kira-x',
      'slice',
      `use kira_ui::{badge, grow, row};
       impl View { fn row(&self) {} fn badge(&self) {} }
       fn a() { badge(); row().bg(c); h_flex().medium(); v_flex().gap_2(); grow(); }`,
    );
    expect(crateShare(view, sharedExports([ui, view]))).toEqual({ shared: 1, layout: 1, own: 2 });
    const own = crate('kira-y', 'slice', 'fn badge() {}\nfn a() { badge(); }');
    expect(crateShare(own, sharedExports([ui, own])).shared).toBe(0);
  });
});

describe('gpui share counter', () => {
  const ui = crate(
    'kira-ui',
    'ui',
    'pub fn badge() -> impl IntoElement {}\npub fn row() -> Div {}\npub fn column() -> Div {}',
  );
  const count = (text: string) => {
    const view = crate('kira-x', 'slice', `use kira_ui::{badge, column, row};\nfn a() { ${text} }`);
    const notes = { neutral: 0 };
    return { ...crateShare(view, sharedExports([ui, view]), notes), neutral: notes.neutral };
  };

  test('reads a look set later on the let of a call', () => {
    expect(
      count(`let mut a = badge(); if on { a = a.bg(c); }
             let b = row(Space::S2); let b = if on { b.rounded(r) } else { b };
             let c = badge(); let c = other; c.bg(x);`),
    ).toEqual({ shared: 1, layout: 0, own: 3, neutral: 0 });
  });

  test('does not share a name that a crate without shared owners defines', () => {
    const query = crate('kira-query', 'query', 'pub fn badge() -> String {}');
    const view = crate('kira-x', 'slice', 'use kira_query::badge;\nfn a() { badge(); }');
    expect(crateShare(view, sharedExports([ui, query, view])).shared).toBe(0);
  });

  test('holds a screen under 90 % to the distance it has left', () => {
    expect(floorExcess({ shared: 9, layout: 0, own: 1 })).toBe(0);
    expect(floorExcess({ shared: 4, layout: 0, own: 1 })).toBe(100);
  });

  test('counts a gapless box around one child as layout', () => {
    expect(
      count(`row(Space::S0).child(a); column(Space::S0).p_2().child(b); h_flex().child(c);`),
    ).toEqual({ shared: 0, layout: 3, own: 0, neutral: 0 });
  });

  test('leaves a row or column that arranges neutral', () => {
    expect(
      count(`row(Space::S2).child(a); row(Space::S0).child(a).child(b);
             column(Space::S0).children(all); row(Space::S0).child(a).when(on, |d| d.child(b));`),
    ).toEqual({ shared: 0, layout: 0, own: 0, neutral: 4 });
  });

  test('reads no own look into a call of a closure the file binds', () => {
    const view = crate('kira-x', 'slice', 'fn a() { let badge = |w| w; badge(1).px(px(4.0)); }');
    expect(crateShare(view, sharedExports([ui, view])).own).toBe(0);
  });

  const share = (text: string) => {
    const view = crate('kira-x', 'slice', text);
    const { shared, layout, own } = crateShare(view, sharedExports([ui, view]));
    return { shared, layout, own };
  };

  test('reads the library h_flex and v_flex as layout helpers, imported or not', () => {
    expect(
      share(`use gpui_component::{h_flex, v_flex};
             fn a() { h_flex().bg(c); v_flex().child(x); }`),
    ).toEqual({ shared: 0, layout: 1, own: 1 });
  });

  test('counts no call of a closure as shared', () => {
    expect(
      share(`use kira_ui::badge;
             fn a() { let badge = |w| w; badge(1); }
             fn b(badge: impl Fn(u8)) { badge(1); }
             fn c() { if let Some(badge) = make() { badge(); } }
             fn d() { badge(); }`),
    ).toEqual({ shared: 1, layout: 0, own: 0 });
  });

  test('reads the surface and rule setters as own look', () => {
    expect(
      share(`fn a() { div().floating_surface(); div().rule_top(); div().section_head(); }`),
    ).toEqual({ shared: 0, layout: 0, own: 3 });
  });

  test('counts a look set on an element no counted call starts, once a chain', () => {
    expect(
      share(`fn a(el: Div) {
               el.bg(c).text_color(c);
               self.head(cx).when(on, |d| d.italic().bg(c));
               cell(1).rounded(r);
               badge().medium(); at.round(); self.font_family(f);
               div().bg(c).text_color(c);
             }`),
    ).toEqual({ shared: 0, layout: 0, own: 5 });
  });
});
