// The one control.filesChooseOpen wrapper for both file-body surfaces. Only {path, name, size}
// crosses back, never bytes; mirrors UploadObjectDialog.vue chooseFile.
import { control } from '../../bridge/control';

export interface PickedFile {
  path: string;
  name: string;
  size: number;
}

export async function chooseBodyFile(title?: string): Promise<PickedFile | null> {
  const res = await control.filesChooseOpen(title ? { title } : undefined);
  if (res.canceled || !res.file) return null;
  return { path: res.file.path, name: res.file.name, size: res.file.size };
}
