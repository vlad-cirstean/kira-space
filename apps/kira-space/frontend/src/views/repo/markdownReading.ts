// The markdown reading view's render pipeline, split out of RepoFileView.vue so that file stays about mounting Monaco.
// `markdown-it` (MIT, no paid tier) over `marked`: its default `html: false` ESCAPES raw HTML, and this view renders a file straight off disk inside the privileged WKWebView, so no second dependency (a DOMPurify-style sanitizer) is needed. Never flip `html` to `true`: that reopens the hole this choice closes.
type MarkdownItInstance = import('markdown-it').MarkdownIt;

let rendererPromise: Promise<MarkdownItInstance> | undefined;

// One renderer instance (memoized below), so one slug map, reset in `renderMarkdownReading` before each `render()` rather than per instance: a fresh Map there would leak collision counters from the previous document.
let seenSlugs = new Map<string, number>();

// GitHub's heading-slug convention (lowercase, spaces to hyphens, strip anything but letters, numbers and hyphens), enough for a same-document `[text](#heading)` link to resolve without full parity. Numbered on collision (`-1`, `-2`, …) so same-named headings get distinct ids.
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
      // `linkify: true` is safe only because every anchor this renderer emits is neutralised at
      // the click handler in RepoFileView.vue — never actually navigated.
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

      // The href goes on `title` (a hover affordance), never followed: RepoFileView.vue's `onReadingClick` calls `preventDefault()` on every anchor click and only scrolls a same-page `#anchor` target.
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

/** Renders `text` (raw markdown source) to sanitised HTML, safe for `v-html` because `html: false` above escapes literal HTML tags. */
export async function renderMarkdownReading(text: string): Promise<string> {
  const md = await loadRenderer();
  seenSlugs = new Map<string, number>();
  return md.render(text);
}
