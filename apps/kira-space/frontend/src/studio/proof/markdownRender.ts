import type { MarkdownIt } from 'markdown-it';

export type MarkdownSegment = { kind: 'html'; html: string } | { kind: 'mermaid'; source: string };

let renderer: Promise<MarkdownIt> | undefined;

// html:false escapes every raw HTML in the text, so no sanitizer is needed (same as the repo
// markdown view). Go refuses links, images and HTML; they are disabled again here so a payload that
// skipped Go still draws as plain text.
function loadRenderer(): Promise<MarkdownIt> {
  renderer ??= import('markdown-it').then(({ default: Ctor }) =>
    new Ctor({ html: false, linkify: false, typographer: false, breaks: false }).disable([
      'link',
      'image',
      'autolink',
      'reference',
      'html_block',
      'html_inline',
    ]),
  );
  return renderer;
}

/** Markdown text to HTML runs with each top-level mermaid fence cut out as its own segment. */
export async function markdownSegments(text: string): Promise<MarkdownSegment[]> {
  const md = await loadRenderer();
  const tokens = md.parse(text, {});
  const out: MarkdownSegment[] = [];
  let run: typeof tokens = [];
  const flush = (): void => {
    if (run.length === 0) return;
    out.push({ kind: 'html', html: md.renderer.render(run, md.options, {}) });
    run = [];
  };
  for (const token of tokens) {
    if (
      token.type === 'fence' &&
      token.level === 0 &&
      token.info.trim().split(/\s+/)[0] === 'mermaid'
    ) {
      flush();
      out.push({ kind: 'mermaid', source: token.content });
    } else {
      run.push(token);
    }
  }
  flush();
  return out;
}
