/**
 * The message-body URL linkification. No `ExternalOpener` port: the host opens a webview link
 * natively. Issue references (`#123`) stay plain text: without repository resolution a link would
 * go nowhere.
 *
 * `linkifySegments` is pure and unit tested (the boundary case: trailing sentence punctuation is
 * not part of the URL); `appendLinkifiedText` is the thin DOM layer (elements, never `innerHTML`)
 * `CommitMeta.vue` calls per message-body line.
 *
 * A URL segment is never a real `<a href>`: the Wails desktop app has no anchor-click interception,
 * so a click navigated the whole window away. `appendLinkifiedText` takes `onOpenExternal`
 * (`undefined` when the host cannot open external URLs) and builds a `<button>` calling it, or
 * inert text when there is none, as `CommitMeta.vue`'s PR row does.
 */
type LinkifiedSegment =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'link'; readonly url: string };

const URL_PATTERN = /https?:\/\/[^\s<>"']+/g;

/** Trailing punctuation a sentence commonly puts right after a URL — a period ending the
 *  sentence, a comma, a closing paren with no matching open paren inside the match — is peeled
 *  back off before the link is built, matching the convention most link-detecting renderers
 *  (GitHub, chat clients) already follow. */
function trimTrailingPunctuation(url: string): string {
  let end = url.length;
  while (end > 0) {
    const ch = url.charAt(end - 1);
    if (ch === '.' || ch === ',' || ch === ';' || ch === ':' || ch === '!' || ch === '?') {
      end--;
      continue;
    }
    if (ch === ')' && !url.slice(0, end - 1).includes('(')) {
      end--;
      continue;
    }
    break;
  }
  return url.slice(0, end);
}

function linkifySegments(text: string): LinkifiedSegment[] {
  const segments: LinkifiedSegment[] = [];
  let lastIndex = 0;
  URL_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null = URL_PATTERN.exec(text);
  while (match !== null) {
    const start = match.index;
    const url = trimTrailingPunctuation(match[0]);
    if (url.length === 0) {
      match = URL_PATTERN.exec(text);
      continue;
    }
    if (start > lastIndex) segments.push({ kind: 'text', text: text.slice(lastIndex, start) });
    segments.push({ kind: 'link', url });
    lastIndex = start + url.length;
    URL_PATTERN.lastIndex = lastIndex;
    match = URL_PATTERN.exec(text);
  }
  if (lastIndex < text.length) segments.push({ kind: 'text', text: text.slice(lastIndex) });
  return segments;
}

/** Button class for a URL in a commit message; Tailwind scans `.ts` source too. */
const LINKIFY_URL_CLASS = 'bg-transparent border-0 p-0 text-info cursor-pointer hover:underline';

/** Appends one line's worth of linkified DOM to `parent` — a text node per plain-text segment,
 *  and per URL segment: a `<button>` (styled via `LINKIFY_URL_CLASS`) calling `onOpenExternal`
 *  when given, or a plain text node (matching `CommitMeta.vue`'s PR row's own inert-text sibling)
 *  when `onOpenExternal` is `undefined` — never a raw `<a href>`. */
export function appendLinkifiedText(
  parent: HTMLElement,
  text: string,
  onOpenExternal: ((url: string) => void) | undefined,
): void {
  for (const segment of linkifySegments(text)) {
    if (segment.kind === 'text') {
      parent.appendChild(document.createTextNode(segment.text));
      continue;
    }
    if (!onOpenExternal) {
      parent.appendChild(document.createTextNode(segment.url));
      continue;
    }
    const button = document.createElement('button');
    button.type = 'button';
    button.className = LINKIFY_URL_CLASS;
    button.textContent = segment.url;
    button.addEventListener('click', () => onOpenExternal(segment.url));
    parent.appendChild(button);
  }
}
