import { type ShallowRef, shallowRef } from 'vue';

export type FileListMode = 'tree' | 'flat';

/** Shared by `DetailState`/`WorkingDetailState`/`StashState`. `selectedFile`'s `-1` means
 * none and is what `reset()` restores. */
export class FileListCursor {
  readonly selectedFile: ShallowRef<number> = shallowRef(-1);
  readonly listMode: ShallowRef<FileListMode> = shallowRef('tree');
  readonly filter: ShallowRef<string> = shallowRef('');

  selectFile(index: number): void {
    this.selectedFile.value = index;
  }

  setListMode(mode: FileListMode): void {
    this.listMode.value = mode;
  }

  setFilter(text: string): void {
    this.filter.value = text;
  }

  reset(): void {
    this.selectedFile.value = -1;
  }
}
