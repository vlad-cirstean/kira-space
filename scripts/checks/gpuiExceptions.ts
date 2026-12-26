/**
 * Named exceptions of the GPUI block checks and of the families that read them: a kind or family,
 * the `file#function` that may hit it (`use` for a line outside any function), and why. An entry
 * that matches nothing fails its check.
 */
export interface Exception {
  id: string;
  /** `<crate>/src/<path>#<function>`. */
  at: string;
  why: string;
}

export const EXCEPTIONS: readonly Exception[] = [
  { id: 'library', at: 'kira-git/src/list.rs#use', why: 'graph rows align with the canvas' },
  { id: 'library', at: 'kira-git/src/view.rs#use', why: 'the graph scroll handle' },
  {
    id: 'raw-list',
    at: 'kira-git/src/list.rs#commit_list',
    why: 'graph rows align with the canvas',
  },
  {
    id: 'hand-press',
    at: 'kira-git/src/search_box.rs#option',
    why: 'an option of the search list, drawn by pick_row, whose keys the box reads',
  },
  {
    id: 'hand-press',
    at: 'kira-git/src/list.rs#commit_row',
    why: 'graph rows align with the canvas',
  },
  { id: 'gpui-list-key-arms', at: 'kira-git/src/view.rs#on_key', why: 'graph keys' },
  {
    id: 'gpui-list-key-arms',
    at: 'kira-git/src/search_box.rs#on_key',
    why: 'the search box sends keys to the shared cursor',
  },
  {
    id: 'hand-press',
    at: 'kira-shell/src/approvals/kinds.rs#header',
    why: 'matrix cells and grips, not a list',
  },
  {
    id: 'hand-press',
    at: 'kira-shell/src/approvals/kinds.rs#row',
    why: 'matrix cells and row grip, not a list',
  },
  {
    id: 'gpui-list-key-arms',
    at: 'kira-api/src/environments/table.rs#cell_key',
    why: 'matrix keys',
  },
  {
    id: 'gpui-submit-chord',
    at: 'kira-ade/src/activity.rs#editor_box',
    why: 'a composer without a dialog',
  },
  {
    id: 'gpui-submit-chord',
    at: 'kira-ade/src/links.rs#link_row',
    why: 'a composer without a dialog',
  },
  {
    id: 'gpui-submit-chord',
    at: 'kira-review/src/review/thread.rs#keys',
    why: 'a composer without a dialog',
  },
  {
    id: 'hand-press',
    at: 'kira-core/src/view/window_drag.rs#window_drag',
    why: 'a window drag, not a press',
  },
  {
    id: 'hand-press',
    at: 'kira-ade/src/plan/day.rs#band_label',
    why: 'a focus stop for a context menu, no press',
  },
  {
    id: 'hand-press',
    at: 'kira-data/src/doc_list.rs#draw_row',
    why: 'the pointer half of a virtual_list row head',
  },
  {
    id: 'hand-press',
    at: 'kira-git/src/review_commits.rs#commit_row',
    why: 'the pointer half of a list row head',
  },
  {
    id: 'hand-overlay',
    at: 'kira-shell/src/prompts/mod.rs#render',
    why: 'the corner stack over a scrim',
  },
  {
    id: 'form-submit',
    at: 'kira-connect/src/credentials_dialog.rs#render',
    why: 'the web dialog has no submit chord',
  },
  {
    id: 'gpui-list-key-arms',
    at: 'kira-api/src/panel.rs#key_down',
    why: 'Shift extends the selection; the plain arrows are the tree scope',
  },
  {
    id: 'gpui-submit-chord',
    at: 'kira-data/src/celleditor/view.rs#enter',
    why: 'stages a cell edit from the input own action, with no dialog',
  },
  {
    id: 'hand-submit',
    at: 'kira-core/src/view/update.rs#render',
    why: 'Retry of a failed check, a state that has no form to submit',
  },
  {
    id: 'hand-submit',
    at: 'kira-connect/src/paste_panel.rs#render',
    why: 'Apply fills the form and submits no dialog',
  },
  {
    id: 'hand-submit',
    at: 'kira-git/src/force_push.rs#body',
    why: 'a second action in the body, beside the footer',
  },
  {
    id: 'error-words',
    at: 'kira-review-window/src/review/removed.rs#lines',
    why: 'removed code, red as the web draws it',
  },
  {
    id: 'loading-words',
    at: 'kira-ops/src/docker/stats.rs#stats_pane',
    why: 'the web draws plain muted words here, no spinner',
  },
  {
    id: 'loading-words',
    at: 'kira-review-window/src/review/sync.rs#render',
    why: 'the web draws plain words beside the pending fetch button',
  },
  {
    id: 'bare-control',
    at: 'kira-ade/src/launch.rs#hosts_dialog',
    why: 'a lone box: the dialog title labels it, as on the web',
  },
  {
    id: 'bare-control',
    at: 'kira-api/src/environments/dialog.rs#agent_row',
    why: 'the host list under its switch, which labels it, as on the web',
  },
  {
    id: 'bare-control',
    at: 'kira-data/src/keyvalue/edit.rs#draft_popover',
    why: 'boxes under the popover title with placeholders only, as on the web',
  },
  {
    id: 'bare-control',
    at: 'kira-ade/src/links.rs#link_add_popover',
    why: 'a lone box: the popover title labels it',
  },
  {
    id: 'bare-control',
    at: 'kira-ade/src/plan/edit.rs#estimate_line',
    why: 'a lone box: the popover title labels it',
  },
  {
    id: 'bare-control',
    at: 'kira-data/src/celleditor/timestamp.rs#timestamp_pane',
    why: 'a lone box: the pane title labels it',
  },
  {
    id: 'hand-press',
    at: 'kira-ops/src/automations/side.rs#group_row',
    why: 'the pointer half of a virtual_list row head',
  },
  { id: 'gpui-row-menu', at: 'kira-git/src/list.rs#commit_row', why: 'graph rows, graph keys' },
  {
    id: 'gpui-row-menu',
    at: 'kira-git/src/list.rs#ref_slot',
    why: 'a ref badge inside a graph row, which keeps the focus',
  },
  {
    id: 'gpui-query-state',
    at: 'kira-git/src/view.rs#banner',
    why: 'retries an action, in an alert that also opens the operations and dismisses',
  },
  {
    id: 'gpui-query-state',
    at: 'kira-git/src/review_commits.rs#commit_list',
    why: 'the label of a load more button while it loads, not a read state',
  },
  {
    id: 'gpui-query-state',
    at: 'kira-ops/src/docker/unavailable.rs#retry',
    why: "the engine's status, not a read: connects again, pending while it does",
  },
  {
    id: 'gpui-query-state',
    at: 'kira-review/src/diff_view.rs#notice',
    why: 'an alert over a diff that stays drawn, with a link retry',
  },
];

/** Takes excepted hits out and remembers which entries were used. */
export function exceptions(list: readonly Exception[] = EXCEPTIONS) {
  const used = new Set<Exception>();
  return {
    excepted(id: string, file: string, fn: string): boolean {
      const hit = list.find((e) => e.id === id && `${file}#${fn}`.endsWith(`/${e.at}`));
      if (hit) used.add(hit);
      return hit !== undefined;
    },
    /** The entries of `ids` that matched nothing. */
    stale(ids: (id: string) => boolean): string[] {
      return list.filter((e) => ids(e.id) && !used.has(e)).map((e) => `${e.id} ${e.at}`);
    },
  };
}
