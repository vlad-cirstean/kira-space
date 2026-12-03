import { describe, expect, test } from 'bun:test';
import type { MonacoModule } from '../../frontend/src/views/repo/monaco';

const { getOrCreateModel } = await import('../../frontend/src/views/repo/monaco');
const { registerDiffEditor, dropRepoDiffTab } = await import(
  '../../frontend/src/views/repo/editors'
);

interface FakeModel {
  isDisposed: () => boolean;
  dispose: () => void;
  getValue: () => string;
  setValue: (text: string) => void;
}

function fakeModel(text: string): FakeModel {
  let disposed = false;
  let value = text;
  return {
    isDisposed: () => disposed,
    dispose: () => {
      disposed = true;
    },
    getValue: () => value,
    setValue: (next: string) => {
      value = next;
    },
  };
}

function fakeMod(): MonacoModule {
  return {
    editor: { createModel: (text: string) => fakeModel(text) },
    Uri: { parse: (s: string) => s },
    // biome-ignore lint/suspicious/noExplicitAny: a minimal structural fake, not the real module
  } as any;
}

function fakeDiffEditor(): import('monaco-editor').editor.IStandaloneDiffEditor {
  // biome-ignore lint/suspicious/noExplicitAny: a minimal structural fake, not the real editor
  return { setModel: () => {}, dispose: () => {} } as any;
}

describe('C14-5: a model uri shared by two open diff tabs is only disposed once both close', () => {
  test('closing the first of two tabs sharing a revision pair leaves the shared model live', () => {
    const mod = fakeMod();
    const sharedUri = 'kira-repo://repo1/a.ts?rev=abc123';
    const onlyTabAUri = 'kira-repo://repo1/a.ts?rev=abc123&side=extra-a';
    const onlyTabBUri = 'kira-repo://repo1/a.ts?rev=abc123&side=extra-b';

    // Two tabs (a commit-diff and a review-diff) resolve to the same shared uri for one side, per getOrCreateModel's cache-hit rule.
    const sharedForA = getOrCreateModel(mod, sharedUri, 'text', 'plaintext');
    const onlyA = getOrCreateModel(mod, onlyTabAUri, 'text', 'plaintext');
    registerDiffEditor('tab-a', [sharedUri, onlyTabAUri], fakeDiffEditor());

    const sharedForB = getOrCreateModel(mod, sharedUri, 'text', 'plaintext');
    const onlyB = getOrCreateModel(mod, onlyTabBUri, 'text', 'plaintext');
    registerDiffEditor('tab-b', [sharedUri, onlyTabBUri], fakeDiffEditor());

    expect(sharedForA).toBe(sharedForB);

    dropRepoDiffTab('tab-a');

    // Regression: closing tab-a disposed the shared model outright, breaking tab-b.
    expect((sharedForA as unknown as FakeModel).isDisposed()).toBe(false);
    // tab-a's own uri, unshared, disposes exactly as before.
    expect((onlyA as unknown as FakeModel).isDisposed()).toBe(true);
    expect((onlyB as unknown as FakeModel).isDisposed()).toBe(false);

    // tab-b resolves to the same live instance, not a recreation.
    const sharedStillForB = getOrCreateModel(mod, sharedUri, 'text', 'plaintext');
    expect(sharedStillForB).toBe(sharedForB);

    dropRepoDiffTab('tab-b');

    // Now the last referencing tab is gone: the shared model is finally disposed.
    expect((sharedForA as unknown as FakeModel).isDisposed()).toBe(true);
    expect((onlyB as unknown as FakeModel).isDisposed()).toBe(true);
  });
});
