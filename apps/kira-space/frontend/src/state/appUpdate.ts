import { createAppUpdateStore } from '@workbench/state/createAppUpdateStore';
import { control } from '../bridge/control';

// The one instance; package components reach it through `appUpdateStoreKey`.
export const useAppUpdateStore = createAppUpdateStore(control, 'Kira Space');
