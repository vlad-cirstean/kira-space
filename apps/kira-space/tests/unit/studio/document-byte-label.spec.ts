import { describe, expect, test } from 'bun:test';
import { createDocumentPageBuilder, unpagedPosition } from '@shared/protocol/page';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../frontend/src/state/pinia';

setActivePinia(pinia);

const documentsPage = await import('../../../frontend/src/studio/views/documents/page');
const { useDocumentRowsStore } = await import(
  '../../../frontend/src/studio/views/shared/document/rows'
);
const documentRowsStore = useDocumentRowsStore();

describe('document byteLabel (P2 R2 #99)', () => {
  test('1. byteLabel reflects the raw UTF-8 byte length, not the UTF-16 string length', () => {
    const body = `{"v":"${'𝌆'.repeat(50)}"}`;
    const expectedBytes = new TextEncoder().encode(body).length;
    // Sanity check the fixture actually exercises the gap this test is for.
    expect(expectedBytes).not.toBe(body.length);

    const tabId = 'byte-label-test-tab';
    const builder = createDocumentPageBuilder();
    builder.push('{"$oid":"abc"}', body);
    const page = builder.finish(unpagedPosition(1));
    documentsPage.setPage(tabId, page);
    documentRowsStore.registerDocumentRows(tabId, (row) => documentsPage.documentRow(tabId, row));

    try {
      const view = documentRowsStore.rowView(tabId, 0);
      expect(view?.byteLabel).toBe(`${expectedBytes} B`);
    } finally {
      documentRowsStore.unregisterDocumentRows(tabId);
      documentRowsStore.resetRows(tabId);
    }
  });

  test('2. an ASCII-only body has an identical byte and string length (the common case stays correct)', () => {
    const body = '{"v":"plain"}';
    const tabId = 'byte-label-test-tab-ascii';
    const builder = createDocumentPageBuilder();
    builder.push('{"$oid":"def"}', body);
    const page = builder.finish(unpagedPosition(1));
    documentsPage.setPage(tabId, page);
    documentRowsStore.registerDocumentRows(tabId, (row) => documentsPage.documentRow(tabId, row));

    try {
      const view = documentRowsStore.rowView(tabId, 0);
      expect(view?.byteLabel).toBe(`${body.length} B`);
    } finally {
      documentRowsStore.unregisterDocumentRows(tabId);
      documentRowsStore.resetRows(tabId);
    }
  });
});
