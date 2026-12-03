// Diff tree seti-ui icon rule via git-ui "./icons" subpath, not the @kira/git-ui index (pulls in
// App.vue, SlickGrid, graph layer). Two-line copy of FileTree.vue `fileIconStyle`.
import { setiIconFor } from '@kira/git-ui/icons';

export function fileIconStyle(path: string): Record<string, string> {
  const icon = setiIconFor(path);
  return { maskImage: icon.maskUrl, WebkitMaskImage: icon.maskUrl, backgroundColor: icon.color };
}
