// Markdown reading render pipeline, split from RepoFileView.vue. `markdown-it` with `html: false`
// escapes raw HTML from disk files; never set it `true`, no sanitizer needed.
type MarkdownItInstance = import('markdown-it').MarkdownIt;

let rendererPromise: Promise<MarkdownItInstance> | undefined;

// One memoized renderer; slug map resets per render so collision counters never leak across
// documents.
let seenSlugs = new Map<string, number>();

// GitHub heading slugs, numbered on collision (`-1`, `-2`) so same-named headings get distinct ids.
function slugify(text: string): string {
  return text
    .toLowerCase()
    .trim()
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .replace(/\s+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
}

function loadRenderer(): Promise<MarkdownItInstance> {
  if (!rendererPromise) {
    rendererPromise = import('markdown-it').then(({ default: MarkdownIt }) => {
      // `linkify: true` is safe since RepoFileView.vue neutralises every anchor at click.
      const md = new MarkdownIt({ html: false, linkify: true, typographer: false, breaks: false });

      md.renderer.rules.heading_open = (tokens, idx, options, _env, renderer) => {
        const inline = tokens[idx + 1];
        let slug = slugify(inline?.type === 'inline' ? inline.content : '') || 'section';
        const collisions = seenSlugs.get(slug) ?? 0;
        seenSlugs.set(slug, collisions + 1);
        if (collisions > 0) slug = `${slug}-${collisions}`;
        tokens[idx].attrSet('id', slug);
        return renderer.renderToken(tokens, idx, options);
      };

      // The href goes on `title`; `onReadingClick` prevents navigation and only scrolls same-page
      // anchors.
      md.renderer.rules.link_open = (tokens, idx, options, _env, renderer) => {
        const href = tokens[idx].attrGet('href');
        if (href) tokens[idx].attrSet('title', href);
        return renderer.renderToken(tokens, idx, options);
      };

      return md;
    });
  }
  return rendererPromise;
}

/** Renders markdown `text` to HTML safe for `v-html`, since `html: false` escapes raw tags. */
export async function renderMarkdownReading(text: string): Promise<string> {
  const md = await loadRenderer();
  seenSlugs = new Map<string, number>();
  return md.render(text);
}
