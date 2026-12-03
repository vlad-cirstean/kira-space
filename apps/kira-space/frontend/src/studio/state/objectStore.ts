import {
  OBJECT_CONTENT_TYPE_SENTINEL,
  OBJECT_FILE_SENTINEL,
  OBJECT_KEY_SENTINEL,
} from '@shared/domain/objectStore';
import { decodePath, encodePath, pathTail } from '@shared/domain/tree';
import { t } from '@theme/i18n';
import type { MenuItem } from '@workbench/state/contextMenu';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { data } from '../bridge/data';
import { useConnectionsStore } from './connections';

// In state/ so project/menu.ts opens the upload dialog without a sideways views/ import.
export const useObjectStoreStore = defineStore('objectStore', () => {
  const state = reactive({
    open: false,
    connectionId: null as string | null,
    /** Bucket or prefix path the uploaded object lands under. */
    containerPath: '',
    /** Tab the dialog opened from, when its stale state gates the upload; null from the tree. */
    tabId: null as string | null,
  });

  function openUploadDialog(connectionId: string, containerPath: string, tabId?: string): void {
    state.connectionId = connectionId;
    state.containerPath = containerPath;
    state.tabId = tabId ?? null;
    state.open = true;
  }

  // Offered only when caps say so (fileTransfer + canInsert) and the connection is writable. Shared
  // by project/menu.ts and Browse rows across the layering rule.
  function uploadMenuItem(connectionId: string, containerPath: string, tabId?: string): MenuItem[] {
    const connectionsStore = useConnectionsStore();
    const caps = connectionsStore.states[connectionId]?.caps;
    const record = connectionsStore.connectionRecord(connectionId);
    if (!caps?.fileTransfer || !caps.canInsert || record?.readOnly) return [];
    return [
      {
        type: 'item',
        id: 'upload-file',
        label: t('studio.browse.upload.label'),
        icon: 'cloud-upload',
        run: () => openUploadDialog(connectionId, containerPath, tabId),
      },
    ];
  }

  function closeUploadDialog(): void {
    state.open = false;
  }

  /** Save dialog, then data.objectDownload; returns the path, null when cancelled. */
  async function downloadObject(
    connectionId: string,
    path: string,
    tabId: string | null,
  ): Promise<string | null> {
    const tail = pathTail(path);
    if (tail?.kind !== 'object') return null;
    const chosen = await control.filesChooseSave(tail.name);
    if (chosen.canceled || !chosen.filePath) return null;
    await data.objectDownload({
      tabId,
      connectionId,
      path,
      destPath: chosen.filePath,
    });
    return chosen.filePath;
  }

  /** Confirm, then data.mutate delete; callers refresh. */
  async function deleteObject(
    connectionId: string,
    path: string,
    tabId: string | null,
  ): Promise<boolean> {
    const tail = pathTail(path);
    if (tail?.kind !== 'object') return false;
    await data.mutate({
      tabId,
      connectionId,
      path,
      ops: [{ kind: 'delete', key: { [OBJECT_KEY_SENTINEL]: tail.name } }],
    });
    return true;
  }

  /** data.mutate insert with the `$file` sentinel; resolves to the new object's path. */
  async function uploadObject(args: {
    connectionId: string;
    containerPath: string;
    key: string;
    sourcePath: string;
    contentType: string;
    tabId: string | null;
  }): Promise<string> {
    await data.mutate({
      tabId: args.tabId,
      connectionId: args.connectionId,
      path: args.containerPath,
      ops: [
        {
          kind: 'insert',
          values: {
            [OBJECT_KEY_SENTINEL]: args.key,
            [OBJECT_FILE_SENTINEL]: args.sourcePath,
            [OBJECT_CONTENT_TYPE_SENTINEL]: args.contentType,
          },
        },
      ],
    });
    const containerSegments = decodePath(args.connectionId, args.containerPath).segments;
    return encodePath([...containerSegments, { kind: 'object', name: args.key }]);
  }

  return {
    ...toRefs(state),
    openUploadDialog,
    uploadMenuItem,
    closeUploadDialog,
    downloadObject,
    deleteObject,
    uploadObject,
  };
});
