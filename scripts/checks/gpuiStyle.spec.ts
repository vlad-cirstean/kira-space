import { describe, expect, test } from 'bun:test';
import { crateShare, sharedExports } from './gpuiShare';
import { type Crate, sourceFile } from './gpuiSource';
import { lengthTokens, metricKey, styleSites } from './gpuiStyle';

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
  ])('counts %s', (_, text, key) => {
    expect(screen(text)).toEqual([key]);
  });

  test('skips zero, flex, borders, token aliases and constants that reach no length', () => {
    const text = `
      const ROW: f32 = lengths::ROW_HEIGHT;
      const LIMIT: f32 = 40.;
      fn a() { div().w(px(0.)).min_w_0().flex_1().border_1().w_full().h(px(ROW)); LIMIT; }
    `;
    expect(screen(text)).toEqual([]);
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
});
