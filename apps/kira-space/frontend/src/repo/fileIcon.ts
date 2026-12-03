// The diff tree's per-language seti-ui icon rule, ported via git-ui's "./icons" subpath export, not a re-export from @kira/git-ui's index.ts (which pulls in App.vue, main.ts, SlickGrid and the graph layer; see gitUiModule.ts). setiFileIcon.ts imports only `seti-icons`, so this stays a two-line copy of FileTree.vue's `fileIconStyle`.
// Shared by AdeFileTreeRow.vue and AdeFileSearchRow.vue so the explorer and search results agree on one icon per language.
import { setiIconFor } from '@kira/git-ui/icons';

export function fileIconStyle(path: string): Record<string, string> {
  const icon = setiIconFor(path);
  return { maskImage: icon.maskUrl, WebkitMaskImage: icon.maskUrl, backgroundColor: icon.color };
}
