import type { EditContent, FileContent, WriteFileResult } from '@shared/domain/repo';
import { control } from '../../bridge/control';

/** What one editable file view reads and writes through: the same hash-guarded pair for each. */
export interface FileEditIo {
  read(): Promise<EditContent>;
  write(text: string, baseHash: string): Promise<WriteFileResult>;
}

/**
 * A viewer read as an edit read: `found` carries the stat hash a save must present, and found text
 * that is not valid UTF-8, or a `.git` pointer file, never edits.
 */
export function editContentOf(c: FileContent): EditContent {
  if (c.kind !== 'found') return { kind: c.kind, text: '', hash: '', language: c.language };
  if (c.readOnly) return { kind: 'readOnly', text: '', hash: '', language: c.language };
  if (c.notUtf8) return { kind: 'notUtf8', text: '', hash: '', language: c.language };
  return { kind: 'found', text: c.text, hash: c.stat?.hash ?? '', language: c.language };
}

export const repoFileIo = (repoId: string, path: string): FileEditIo => ({
  read: () => control.codeWorkspaceReadFileForEdit(repoId, path),
  write: (text, baseHash) => control.codeWorkspaceWriteFile(repoId, path, text, baseHash),
});

export const localFileIo = (path: string): FileEditIo => ({
  read: () => control.openedFilesRead(path).then(editContentOf),
  write: (text, baseHash) => control.openedFilesWrite(path, text, baseHash),
});

export const taskFileIo = (branchId: string, path: string): FileEditIo => ({
  // No ifStat, so the answer is never `unchanged`.
  read: async () => {
    const c = await control.adeTaskFileRead(branchId, path);
    if (c.kind === 'unchanged') throw new Error('task file read answered unchanged without ifStat');
    return editContentOf(c);
  },
  write: (text, baseHash) => control.adeTaskFileWrite(branchId, path, text, baseHash),
});
