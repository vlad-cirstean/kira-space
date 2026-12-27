// The UI driver's own suite: the cases live beside the driver, this runs them on the app's probe.

import { defineDriverContract } from '@workbench/testing/ui/driver/contract/cases';
import { probeTest } from './fixtures';
import { IPC } from './support/ipcChannels';

defineDriverContract(probeTest, IPC.appInfo);
