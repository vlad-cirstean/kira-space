import type { MaskReviewListing } from '@shared/domain/maskReview';
import { onWeb } from '@workbench/testing/ui/driver/web';
import { contract } from '../../support/contract';
import { IPC } from '../../support/ipcChannels';
import { openConnectionTab, type Relaunch } from './connectionForm';

// Opens the connection dialog's Privacy tab on a mocked sqlite connection. The review listing is
// the privacy-masking contract.

const listing = () =>
  contract<MaskReviewListing>('privacy-masking', 'MaskRulesService.ReviewColumns');

export interface Draft {
  reviewed?: string[];
  masks?: { table?: string; column: string; kind: string }[];
  mcp?: boolean;
}

function draftFile(d: Draft) {
  const mcp = d.mcp ?? true;
  const lines = ['name: Local', 'kind: sqlite', ...(mcp ? ['mcp:', '  enabled: true'] : [])];
  const value: Record<string, unknown> = { name: 'Local', kind: 'sqlite' };
  if (mcp) value.mcp = { enabled: true };
  if (d.reviewed) {
    lines.push('mask_review:', '  columns:', ...d.reviewed.map((x) => `    - ${x}`));
    value.mask_review = { columns: d.reviewed };
  }
  if (d.masks) {
    lines.push(
      'masks:',
      ...d.masks.flatMap((m) => [
        `  - column: ${m.column}`,
        ...(m.table ? [`    table: ${m.table}`] : []),
        `    kind: ${m.kind}`,
      ]),
    );
    value.masks = d.masks.map(({ table, column, kind }) => ({ table, column, kind }));
  }
  return { text: `${lines.join('\n')}\n`, value, problem: null };
}

export function openPrivacy(relaunch: Relaunch, d: Draft = {}) {
  return openConnectionTab(relaunch, draftFile(d), 'privacy', [
    { channel: IPC.maskReviewColumns, response: listing() },
    { channel: IPC.maskReviewPending, response: { count: 0 } },
  ]);
}

export async function openPrivacyTab(relaunch: Relaunch, d: Draft = {}) {
  return (await openPrivacy(relaunch, d)).page;
}

export type Page = Awaited<ReturnType<typeof openPrivacyTab>>;

/** The web states the kind with a native select, GPUI with a menu button. */
export async function pickKind(page: Page, kind: string) {
  const picker = page.locator('[data-testid="mask-rule-add-kind"]');
  let web = false;
  await onWeb(page, async () => {
    web = true;
    await picker.selectOption(kind);
  });
  if (web) return;
  await picker.click();
  await page.locator(`[data-testid="mask-kind-menu-${kind}"]`).click();
}
